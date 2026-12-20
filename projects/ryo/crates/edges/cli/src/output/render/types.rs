//! Types shared across the private `Render` adapters.
use crate::outcome::Outcome;
use anstream::adapter::StripBytes;
use anstream::{AutoStream, ColorChoice};
use instrumentation::PointName;
use std::io::{BufWriter, Result as IoResult, Sink, Stdout, Write};
#[cfg(test)]
use std::io::{Cursor, Error as IoError, ErrorKind};
use std::process::{Child, ChildStdin, ExitStatus};
use std::sync::{Arc, Mutex, PoisonError};

/// Whether a render targets the interactive console or a redirected buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PagerTarget {
    /// Output targets process stdout and may spawn a pager when stdout is a terminal.
    Console,
    /// Output is redirected to a buffer or test sink and must not spawn a pager.
    Redirected,
}

/// Scoped tracing progress guard returned by `RenderOutboundPort::install_progress`.
pub(crate) enum ProgressGuard {
    /// Progress subscriber installed for the lifetime of this guard.
    Installed {
        /// Active tracing default subscriber guard kept alive until drop.
        _guard: tracing::subscriber::DefaultGuard,
    },
    /// No progress subscriber installed (silent or non-interactive output).
    Inactive,
}

impl From<Option<tracing::subscriber::DefaultGuard>> for ProgressGuard {
    fn from(value: Option<tracing::subscriber::DefaultGuard>) -> Self {
        match value {
            Some(guard) => Self::Installed { _guard: guard },
            None => Self::Inactive,
        }
    }
}

/// Which representation an answer renderer consumes so callers encode only what is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnswerForm {
    /// Human-readable text (terminal or markdown).
    Text,
    /// Compact JSON text encoded by the command's `schemas.rs`.
    Json,
    /// Suppressed (`--quiet`): neither form is encoded.
    None,
}

/// One pre-encoded answer handed to a renderer after selecting [`AnswerForm`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EncodedAnswer {
    /// Human-readable text for terminal or markdown output.
    Text(String),
    /// Compact JSON text (without trailing newline) for `--format json`.
    Json(String),
    /// Suppressed payload for `--quiet`.
    None,
}

/// Plain stdout bytes collected in capture mode.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CapturedBytes(Vec<u8>);

impl CapturedBytes {
    /// Wraps captured output bytes.
    #[must_use = "store or unwrap CapturedBytes"]
    pub(crate) const fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Unwraps the collected bytes.
    #[must_use = "use the unwrapped stdout bytes"]
    pub(crate) fn into_vec(self) -> Vec<u8> {
        self.0
    }
}

/// Outcome and optional captured stdout bytes produced by one CLI invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InvocationOutcome {
    /// Process exit outcome of the invocation.
    pub(crate) outcome: Outcome,
    /// Captured plain stdout bytes (empty in console mode).
    pub(crate) captured: CapturedBytes,
}

impl InvocationOutcome {
    /// Builds an invocation outcome with no captured output bytes.
    #[must_use = "return InvocationOutcome from command dispatch"]
    pub(crate) const fn uncaptured(outcome: Outcome) -> Self {
        Self {
            outcome,
            captured: CapturedBytes(Vec::new()),
        }
    }
}

/// Whether a CLI invocation writes to the console or captures stdout into a returned buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutputMode {
    /// Write answers directly to process stdout.
    Console,
    /// Capture plain answers into an in-memory buffer returned to the caller.
    Capture,
}

/// The formats an answer is printed in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Format {
    /// Text for a person, styled where stdout takes styles.
    #[default]
    Terminal,
    /// One JSON document, for a program to read.
    Json,
    /// The same text as markdown, never styled.
    Markdown,
    /// Nothing: `--quiet`, where the exit code is the answer.
    #[value(skip)]
    Quiet,
}

/// How a streamed answer reaches stdout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Document {
    /// One JSON document, buffered until the run ends well.
    Whole,
    /// Text, written row by row as it comes.
    Lines,
}

/// Outbound destination selected by the CLI root for one invocation (`Console` or `Captured`).
pub(crate) trait DestinationServicePort: Clone + Send + Sync + 'static {
    /// Classifies whether this destination targets the interactive console or a redirected sink.
    fn pager_target(&self) -> PagerTarget;

    /// Writes `bytes` to this destination and flushes it, holding the stdout lock for the console.
    ///
    /// # Errors
    ///
    /// Propagates any write or flush I/O failure.
    fn write_bytes(&self, bytes: &[u8]) -> IoResult<()>;

    /// Opens a buffered stream targeting this destination.
    fn stream(&self) -> Stream;

    /// Opens a buffered stream targeting this destination with ANSI escapes stripped unconditionally.
    fn plain_stream(&self) -> Stream;
}

/// Destination service selected by the caller for a single invocation.
#[derive(Clone, Debug)]
pub(crate) enum DestinationService {
    /// Normal process stdout with terminal detection.
    Console,
    /// Collect redirected plain text in the caller’s buffer.
    Captured(Held),
    /// A buffer preserving ANSI escapes on `stream()` and stripping them only on `plain_stream()`,
    /// used in tests to prove Markdown selects `plain_stream()`.
    #[cfg(test)]
    StyledCaptured(Held),
    /// A zero-capacity destination for checking how renderers handle refused writes.
    #[cfg(test)]
    Full,
    /// A destination whose stream refuses every write with the supplied error kind.
    #[cfg(test)]
    Refusing(ErrorKind),
    /// A destination whose stream accepts writes and refuses `flush` with the supplied error kind.
    #[cfg(test)]
    RefusingFlush(ErrorKind),
}

impl DestinationServicePort for DestinationService {
    fn pager_target(&self) -> PagerTarget {
        match self {
            Self::Console => PagerTarget::Console,
            Self::Captured(_) => PagerTarget::Redirected,
            #[cfg(test)]
            Self::StyledCaptured(_) | Self::Full | Self::Refusing(_) | Self::RefusingFlush(_) => {
                PagerTarget::Redirected
            }
        }
    }

    fn write_bytes(&self, bytes: &[u8]) -> IoResult<()> {
        match self {
            Self::Console => {
                let mut stdout = anstream::stdout().lock();
                stdout.write_all(bytes)?;
                stdout.flush()
            }
            Self::Captured(buffer) => {
                let mut out = Plain::new(buffer.clone());
                out.write_all(bytes)?;
                out.flush()
            }
            #[cfg(test)]
            Self::StyledCaptured(buffer) => {
                let mut out = buffer.clone();
                out.write_all(bytes)?;
                out.flush()
            }
            #[cfg(test)]
            Self::Full => {
                let mut out = Cursor::new([]);
                out.write_all(bytes)?;
                out.flush()
            }
            #[cfg(test)]
            Self::Refusing(kind) => Err(IoError::from(*kind)),
            #[cfg(test)]
            Self::RefusingFlush(kind) => Err(IoError::from(*kind)),
        }
    }

    fn stream(&self) -> Stream {
        match self {
            Self::Console => Stream(Output::Console(BufWriter::new(anstream::stdout()))),
            Self::Captured(buffer) => Stream(Output::Captured(Plain::new(buffer.clone()))),
            #[cfg(test)]
            Self::StyledCaptured(buffer) => {
                Stream(Output::StyledCaptured(BufWriter::new(buffer.clone())))
            }
            #[cfg(test)]
            Self::Full => Stream(Output::Full(Cursor::new([]))),
            #[cfg(test)]
            Self::Refusing(kind) => Stream(Output::Refusing(*kind)),
            #[cfg(test)]
            Self::RefusingFlush(kind) => Stream(Output::RefusingFlush(*kind)),
        }
    }

    fn plain_stream(&self) -> Stream {
        match self {
            Self::Console => Stream(Output::PlainConsole(Plain::new(anstream::stdout()))),
            Self::Captured(buffer) => Stream(Output::Captured(Plain::new(buffer.clone()))),
            #[cfg(test)]
            Self::StyledCaptured(buffer) => Stream(Output::Captured(Plain::new(buffer.clone()))),
            #[cfg(test)]
            Self::Full => Stream(Output::Full(Cursor::new([]))),
            #[cfg(test)]
            Self::Refusing(kind) => Stream(Output::Refusing(*kind)),
            #[cfg(test)]
            Self::RefusingFlush(kind) => Stream(Output::RefusingFlush(*kind)),
        }
    }
}

/// A destination opened after the command successfully computed its rows.
pub(crate) enum Opened {
    /// A local stream with no subprocess to reap.
    Direct(Stream),
    /// Wait for the pager after dropping its input pipe.
    Pager(Child, Option<Stream>),
}

impl Opened {
    /// Borrow the writer until delivery finishes. A pager may have no input pipe.
    pub(crate) fn stream(&mut self) -> Option<&mut Stream> {
        match self {
            Self::Direct(out) => Some(out),
            Self::Pager(_, input) => input.as_mut(),
        }
    }

    /// Close the input pipe before waiting for the pager.
    ///
    /// # Errors
    /// Returns an error if the child cannot be reaped.
    pub(crate) fn finish(self) -> IoResult<()> {
        if let Self::Pager(mut child, input) = self {
            drop(input);
            let _: ExitStatus = child.wait()?;
        }
        Ok(())
    }
}

/// Reports use a buffered console and can move to a worker thread.
pub(crate) struct Stream(Output<BufWriter<AutoStream<Stdout>>>);

/// Output opened for one answer or report.
pub(crate) enum Output<C> {
    /// The invocation's console writer.
    Console(C),
    /// Process stdout with ANSI escapes stripped unconditionally (used by Markdown).
    PlainConsole(Plain<AutoStream<Stdout>>),
    /// Plain output captured by the caller.
    Captured(Plain<Held>),
    /// Styled output captured without stripping ANSI (used to test `stream()` vs `plain_stream()`).
    #[cfg(test)]
    StyledCaptured(BufWriter<Held>),
    /// A pager that accepts ANSI styles.
    StyledPager(BufWriter<ChildStdin>),
    /// A pager with styles disabled.
    PlainPager(Plain<ChildStdin>),
    /// Suppressed output.
    Quiet(Sink),
    /// A writer that refuses every nonempty write.
    #[cfg(test)]
    Full(Cursor<[u8; 0]>),
    /// A writer that refuses every write with the supplied error kind.
    #[cfg(test)]
    Refusing(ErrorKind),
    /// A writer that accepts writes and refuses `flush` with the supplied error kind.
    #[cfg(test)]
    RefusingFlush(ErrorKind),
}

impl Stream {
    /// Apply the console's resolved style policy to the pager pipe.
    pub(crate) fn pager(input: ChildStdin, choice: ColorChoice) -> Self {
        if choice == ColorChoice::Never {
            Self(Output::PlainPager(Plain::new(input)))
        } else {
            Self(Output::StyledPager(BufWriter::new(input)))
        }
    }

    /// Suppressed output stream for `--quiet`.
    pub(crate) fn quiet() -> Self {
        Self(Output::Quiet(std::io::sink()))
    }

    /// Returns `true` when this stream is backed by the unconditional ANSI-stripping console.
    #[cfg(test)]
    pub(crate) fn is_plain_console(&self) -> bool {
        matches!(self.0, Output::PlainConsole(_))
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> IoResult<()> {
        self.0.flush()
    }
}

impl<C: Write> Write for Output<C> {
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        match self {
            Self::Console(out) => out.write(buf),
            Self::PlainConsole(out) => out.write(buf),
            Self::Captured(out) => out.write(buf),
            #[cfg(test)]
            Self::StyledCaptured(out) => out.write(buf),
            Self::StyledPager(out) => out.write(buf),
            Self::PlainPager(out) => out.write(buf),
            Self::Quiet(out) => out.write(buf),
            #[cfg(test)]
            Self::Full(out) => out.write(buf),
            #[cfg(test)]
            Self::Refusing(kind) => Err(IoError::from(*kind)),
            #[cfg(test)]
            Self::RefusingFlush(_) => Ok(buf.len()),
        }
    }

    fn flush(&mut self) -> IoResult<()> {
        match self {
            Self::Console(out) => out.flush(),
            Self::PlainConsole(out) => out.flush(),
            Self::Captured(out) => out.flush(),
            #[cfg(test)]
            Self::StyledCaptured(out) => out.flush(),
            Self::StyledPager(out) => out.flush(),
            Self::PlainPager(out) => out.flush(),
            Self::Quiet(out) => out.flush(),
            #[cfg(test)]
            Self::Full(out) => out.flush(),
            #[cfg(test)]
            Self::Refusing(_) => Ok(()),
            #[cfg(test)]
            Self::RefusingFlush(kind) => Err(IoError::from(*kind)),
        }
    }
}

/// Strip ANSI sequences incrementally, including escapes split across writes.
pub(crate) struct Plain<W: Write> {
    /// State shared by consecutive writes.
    strip: StripBytes,
    /// Coalesce the printable fragments before writing them.
    out: BufWriter<W>,
}

impl<W: Write> Plain<W> {
    /// Begin a fresh stream with no pending escape.
    fn new(out: W) -> Self {
        Self {
            strip: StripBytes::default(),
            out: BufWriter::new(out),
        }
    }
}

impl<W: Write> Write for Plain<W> {
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        for text in self.strip.strip_next(buf) {
            self.out.write_all(text)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> IoResult<()> {
        self.out.flush()
    }
}

/// Production calls that render a command result.
#[derive(Clone, Copy, Debug)]
pub(crate) enum RenderPoint {
    /// Encode and deliver rows (streamed row-by-row for `Document::Lines`, buffered whole-document
    /// before writing and flushing for `Document::Whole`).
    Rows,
    /// Write the JSON document and trailing newline.
    Json,
    /// Strip styles and write the text.
    Markdown,
    /// Render text using the selected pager or buffer.
    Terminal,
    /// Suppress the answer.
    Quiet,
}

impl From<RenderPoint> for PointName {
    fn from(point: RenderPoint) -> Self {
        match point {
            RenderPoint::Rows => const { instrumentation::point_literal(b"cli.render.rows") },
            RenderPoint::Json => const { instrumentation::point_literal(b"cli.render.json") },
            RenderPoint::Markdown => {
                const { instrumentation::point_literal(b"cli.render.markdown") }
            }
            RenderPoint::Terminal => {
                const { instrumentation::point_literal(b"cli.render.terminal") }
            }
            RenderPoint::Quiet => const { instrumentation::point_literal(b"cli.render.quiet") },
        }
    }
}

/// Run-scoped state shared by the render implementations.
#[derive(Clone, Debug)]
pub(crate) struct RenderSession<I, P> {
    /// The root's choice of instruments.
    pub(crate) kit: I,
    /// The progress display for this invocation.
    pub(crate) slot: P,
}

/// Captured output shared by the invocation and its selected destination.
#[derive(Clone, Debug, Default)]
pub(crate) struct Held(Arc<Mutex<Vec<u8>>>);

impl Held {
    /// Return the complete document and release the backing buffer.
    pub(crate) fn take(&self) -> Vec<u8> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Write for Held {
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}
