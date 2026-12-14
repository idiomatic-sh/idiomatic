//! How a command's answer is printed: one `--format` switch, the one place an answer is
//! written. A command hands over its answer and never knows the format: json is
//! what its `schemas.rs` writes ([`Encoded`]), markdown is its text, and terminal is its text,
//! styled where stdout takes styles and paged through `less -FRX` on a terminal.
//!
//! On stderr, `PresentationServicePort::fail` prints the error and the next step from `crate::outcome::remedy`.
//! Long commands also show one line of [`progress`]. The `--quiet` flag keeps only the error.

pub(crate) mod pager;
pub(crate) mod progress;
pub(crate) mod render;
pub(crate) mod schemas;

#[cfg(test)]
#[path = "output_test.rs"]
mod tests;

use std::io::Write as _;

use crate::outcome::Outcome;
use crate::outcome::remedy::Remedy;
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::{Document, Format};

/// Writes lines directly or collects a document until its encoding succeeds.
pub(crate) enum Frame<'a, W> {
    /// Direct line output.
    Lines(&'a mut W),
    /// Buffer awaiting successful encoding.
    Whole(&'a mut Vec<u8>),
}

impl<W: std::io::Write> std::io::Write for Frame<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Lines(out) => out.write(buf),
            Self::Whole(out) => out.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Lines(out) => out.flush(),
            Self::Whole(out) => out.flush(),
        }
    }
}

/// Writes a finished [`ryo_query::RunReport`] to a stream in either JSON (`Document::Whole`) or tabular text
/// (`Document::Lines`) form.
#[derive(Debug)]
pub(crate) struct RowWriter<C, I> {
    /// The codec for stored spans and node identities.
    cells: C,
    /// Framing selected for this invocation.
    document: Document,
    /// Recorder selected by the CLI composition root.
    kit: I,
}

impl<C, I> RowWriter<C, I> {
    /// Bind cell interpretation and output framing once for the command.
    pub(crate) const fn new(cells: C, document: Document, kit: I) -> Self {
        Self {
            cells,
            document,
            kit,
        }
    }
}

/// The `--format` switch every command flattens into its arguments, with `--json` and
/// `-q/--quiet`, the spellings other command lines use.
#[derive(Clone, Copy, Debug, clap::Args)]
pub(crate) struct FormatSwitch {
    /// The format the answer is printed in.
    #[arg(long, value_enum, default_value_t)]
    format: Format,
    /// Print the answer as one JSON document: `--format json`.
    #[arg(long, conflicts_with = "format")]
    json: bool,
    /// Print no answer; the exit code says how the command ended, and errors still go to stderr.
    #[arg(short, long, conflicts_with_all = ["format", "json"])]
    quiet: bool,
}

impl FormatSwitch {
    /// The format chosen.
    #[must_use = "pass Format to output::render::factory::render"]
    pub(crate) const fn format(self) -> Format {
        if self.quiet {
            Format::Quiet
        } else if self.json {
            Format::Json
        } else {
            self.format
        }
    }
}

/// Common delivery and diagnostics for any renderer.
pub(crate) trait PresentationServicePort: Render {
    /// Encode an answer when the selected renderer requests one.
    ///
    /// # Errors
    /// Returns any encoding or output error.
    fn answer(&self, answer: &impl Encoded) -> std::io::Result<()>;

    /// Settle progress and deliver one complete answer.
    fn present(&self, answer: &impl Encoded, outcome: Outcome) -> Outcome;

    /// Report a failure and its remedy on stderr.
    fn fail(&self, error: &(impl std::error::Error + Remedy), outcome: Outcome) -> Outcome;
}

impl<R: Render> PresentationServicePort for R {
    /// Let the selected format decide whether it needs a payload before encoding it.
    fn answer(&self, answer: &impl Encoded) -> std::io::Result<()> {
        match self.answer_writer() {
            Some(writer) => writer(answer),
            None => Ok(()),
        }
    }

    /// Prints `answer` through `render` and ends the command as `outcome`, or as
    /// [`Outcome::Error`] when stdout refuses it: the answer never reached its reader. A
    /// reader that closed the pipe (`| head`) took what it wanted, so the outcome stands.
    fn present(&self, answer: &impl Encoded, outcome: Outcome) -> Outcome {
        self.settle();
        delivery(self.answer(answer), outcome)
    }

    /// Says why the command could not answer, `error` with each cause beneath it once
    /// (`error: cause: cause`), then what to do next (`help: …`), on stderr in every format,
    /// and ends the command as `outcome`, unless stderr refuses delivery.
    fn fail(&self, error: &(impl std::error::Error + Remedy), outcome: Outcome) -> Outcome {
        self.settle();
        let mut message = error.to_string();
        let mut cause = error.source();
        while let Some(source) = cause {
            message.push_str(": ");
            message.push_str(&source.to_string());
            cause = source.source();
        }
        match writeln!(
            anstream::stderr().lock(),
            "error: {message}\nhelp: {}",
            error.next()
        ) {
            Ok(()) => outcome,
            Err(_) => Outcome::Error,
        }
    }
}

/// Preserve the command outcome when the reader intentionally closed its end of the pipe.
pub(crate) fn delivery(result: std::io::Result<()>, outcome: Outcome) -> Outcome {
    match result {
        Err(failed) if failed.kind() != std::io::ErrorKind::BrokenPipe => unwritten(&failed),
        Ok(()) | Err(_) => outcome,
    }
}

/// Writes to `out` the answer `body` produces, in the way `render` needs: as [`Document::Whole`],
/// one complete document written only when `body` ends well, so that a run that stops leaves no
/// part of a document behind; row by row as [`Document::Lines`] otherwise.
///
/// # Errors
///
/// `body`'s own failure, or `unwritable` of the error `out` refused the document with.
pub(crate) fn written<E, W>(
    document: Document,
    mut out: W,
    body: impl FnOnce(Frame<'_, W>) -> Result<(), E>,
    unwritable: impl FnOnce(&std::io::Error) -> E,
) -> Result<(), E>
where
    W: std::io::Write + Send,
{
    if document != Document::Whole {
        return body(Frame::Lines(&mut out));
    }
    let mut held = Vec::new();
    body(Frame::Whole(&mut held))?;
    out.write_all(&held)
        .and_then(|()| out.flush())
        .map_err(|error| unwritable(&error))
}

/// Ends a command whose answer stdout `failed` to take, as [`Outcome::Error`]: the answer
/// never reached its reader, which stderr says with what to do next.
pub(crate) fn unwritten(failed: &std::io::Error) -> Outcome {
    // Nothing is left to say when stderr is gone; the exit code still says it.
    let _ignored: std::io::Result<()> = writeln!(
        anstream::stderr(),
        "error: could not write the answer to stdout: {failed}\nhelp: give the command a stdout that takes its answer (a full disk or a closed file refuses it), or pass `--quiet`"
    );
    Outcome::Error
}

/// Says that the command panicked: what happened, where, and where to report it, on stderr,
/// in place of Rust's own text; the command then ends as [`Outcome::Error`].
pub(crate) fn panicked(panic: &std::panic::PanicHookInfo<'_>) {
    let detail = panic_detail(panic.location(), panic.payload_as_str());
    // Nothing is left to say when stderr is gone.
    let _ignored: std::io::Result<()> = writeln!(
        std::io::stderr(),
        "error: internal error in {} {}{detail}\nhelp: this is a bug; please report it, with the command line you ran: {}/issues/new",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_REPOSITORY"),
    );
}

/// Preserve the location when supplied and explain a non-text panic payload.
fn panic_detail(location: Option<&std::panic::Location<'_>>, payload: Option<&str>) -> String {
    let message = payload.unwrap_or("panic with a non-text payload");
    match location {
        Some(at) => format!(" at {}:{}: {message}", at.file(), at.line()),
        None => format!(": {message}"),
    }
}
