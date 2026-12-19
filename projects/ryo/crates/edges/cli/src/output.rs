//! How a command's answer is printed: one `--format` switch, the one place an answer is
//! written. A command hands over its encoded answer and never knows the format: json is
//! what its `schemas.rs` writes, markdown is its text, and terminal is its text,
//! styled where stdout takes styles and paged through `less -FRX` on a terminal.
//!
//! On stderr, `PresentationServicePort::fail` prints the error and the next step from `crate::outcome::remedy`.
//! Long commands also show one line of [`progress`]. The `--quiet` flag keeps only the error.
use crate::outcome::Outcome;
use crate::outcome::remedy::Next;
use crate::output::render::interface::RenderOutboundPort;
use crate::output::render::types::{AnswerForm, Document, EncodedAnswer, Format};
use ryo_query::inbound::use_cases::query::types::RunReport;
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::cells::types::{Locatedness, NodeId};
use ryo_table::table::types::{ByteSpan, Position};
use std::error::Error as ErrorError;
use std::io::{Error as IoError, ErrorKind, Result as IoResult, Write};
use std::panic::{Location, PanicHookInfo};

pub(crate) mod pager;
pub(crate) mod progress;
pub(crate) mod render;
pub(crate) mod schemas;

#[cfg(test)]
#[path = "output_test.rs"]
mod tests;

/// Writes a finished [`ryo_query::inbound::use_cases::query::types::RunReport`] to a stream in
/// either JSON (`Document::Whole`) or streamed tabular text (`Document::Lines`) form.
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

/// Encode a completed query using the framing and cell codec selected at composition.
pub(crate) trait ReportWriterServicePort {
    /// Streams `report` as sequential UTF-8 chunks: row-by-row for [`Document::Lines`], or one
    /// complete buffered JSON document for [`Document::Whole`].
    fn stream_report<'a>(
        &'a self,
        report: &'a RunReport,
    ) -> impl Iterator<Item = IoResult<String>> + 'a;
}

/// Only the cell interpretation needed when printing a query result.
pub(crate) trait CellDisplayServicePort {
    /// Return the file-local position used in a qualified node identity.
    fn node_position(&self, node: NodeId) -> Position;
    /// Distinguish a missing span from a range in the input file.
    fn location(&self, span: ByteSpan) -> Locatedness;
}

impl<C: CellsServicePort> CellDisplayServicePort for C {
    fn node_position(&self, node: NodeId) -> Position {
        CellsServicePort::node_position(self, node)
    }

    fn location(&self, span: ByteSpan) -> Locatedness {
        CellsServicePort::location(self, span)
    }
}

/// Common delivery and diagnostics for any renderer.
pub(crate) trait PresentationServicePort: RenderOutboundPort {
    /// Deliver a pre-encoded answer (or encoding failure) through the selected renderer.
    ///
    /// # Errors
    /// Returns any encoding or output error.
    fn answer(&self, answer: IoResult<EncodedAnswer>) -> IoResult<()>;

    /// Settle progress and deliver one complete answer.
    fn present(&self, answer: IoResult<EncodedAnswer>, outcome: Outcome) -> Outcome;

    /// Settle progress and stream encoded chunks through the selected renderer, skipping
    /// iteration completely when the renderer emits no answer (`--quiet`).
    ///
    /// # Errors
    /// Returns any encoding, write, flush, or pager-reaping error.
    fn write_stream(&self, chunks: impl Iterator<Item = IoResult<String>>) -> IoResult<()>;

    /// Report a failure and its remedy on stderr.
    fn fail(&self, error: &impl ErrorError, next: Next, outcome: Outcome) -> Outcome;
}

impl<R: RenderOutboundPort> PresentationServicePort for R {
    /// Deliver the encoded answer through the selected format adapter.
    fn answer(&self, answer: IoResult<EncodedAnswer>) -> IoResult<()> {
        self.write_answer(answer)
    }

    /// Prints `answer` through `render` and ends the command as `outcome`, or as
    /// [`Outcome::Error`] when stdout refuses it: the answer never reached its reader. A
    /// reader that closed the pipe (`| head`) took what it wanted, so the outcome stands.
    fn present(&self, answer: IoResult<EncodedAnswer>, outcome: Outcome) -> Outcome {
        self.settle();
        delivery(self.answer(answer), outcome)
    }

    fn write_stream(&self, chunks: impl Iterator<Item = IoResult<String>>) -> IoResult<()> {
        self.settle();
        if self.answer_form() == AnswerForm::None {
            return Ok(());
        }
        let mut ended = Ok(());
        let delivered = self.open_stream().and_then(|mut opened| {
            ended = opened.stream().map_or(Ok(()), |out| {
                for chunk in chunks {
                    let text = chunk?;
                    Write::write_all(out, text.as_bytes())?;
                }
                Write::flush(out)
            });
            opened.finish()
        });
        ended.and(delivered)
    }

    /// Says why the command could not answer, `error` with each cause beneath it once
    /// (`error: cause: cause`), then what to do next (`help: …`), on stderr in every format,
    /// and ends the command as `outcome`, unless stderr refuses delivery.
    fn fail(&self, error: &impl ErrorError, next: Next, outcome: Outcome) -> Outcome {
        self.settle();
        let mut message = error.to_string();
        let mut cause = error.source();
        while let Some(source) = cause {
            message.push_str(": ");
            message.push_str(&source.to_string());
            cause = source.source();
        }
        match Write::write_fmt(
            &mut anstream::stderr().lock(),
            format_args!("error: {message}\nhelp: {next}\n"),
        ) {
            Ok(()) => outcome,
            Err(_) => Outcome::Error,
        }
    }
}

/// Preserve the command outcome when the reader intentionally closed its end of the pipe.
pub(crate) fn delivery(result: IoResult<()>, outcome: Outcome) -> Outcome {
    match result {
        Err(failed) if failed.kind() != ErrorKind::BrokenPipe => unwritten(&failed),
        Ok(()) | Err(_) => outcome,
    }
}

/// Ends a command whose answer stdout `failed` to take, as [`Outcome::Error`]: the answer
/// never reached its reader, which stderr says with what to do next.
pub(crate) fn unwritten(failed: &IoError) -> Outcome {
    // Nothing is left to say when stderr is gone; the exit code still says it.
    let _ignored: IoResult<()> = writeln!(
        anstream::stderr(),
        "error: could not write the answer to stdout: {failed}\nhelp: give the command a stdout that takes its answer (a full disk or a closed file refuses it), or pass `--quiet`"
    );
    Outcome::Error
}

/// Says that the command panicked: what happened, where, and where to report it, on stderr,
/// in place of Rust's own text; the command then ends as [`Outcome::Error`].
pub(crate) fn panicked(panic: &PanicHookInfo<'_>) {
    let detail = panic_detail(panic.location(), panic.payload_as_str());
    // Nothing is left to say when stderr is gone.
    let _ignored: IoResult<()> = writeln!(
        std::io::stderr(),
        "error: internal error in {} {}{detail}\nhelp: this is a bug; please report it, with the command line you ran: {}/issues/new",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_REPOSITORY"),
    );
}

/// Preserve the location when supplied and explain a non-text panic payload.
fn panic_detail(location: Option<&Location<'_>>, payload: Option<&str>) -> String {
    let message = payload.unwrap_or("panic with a non-text payload");
    match location {
        Some(at) => format!(" at {}:{}: {message}", at.file(), at.line()),
        None => format!(": {message}"),
    }
}
