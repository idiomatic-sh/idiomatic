//! Types shared across the private `Render` adapters.

use std::sync::{Arc, Mutex, PoisonError};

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

/// Destination selected by the caller for a single invocation.
#[derive(Clone, Debug)]
pub(crate) enum Destination {
    /// Normal process stdout with terminal detection.
    Console,
    /// Collect redirected plain text in the caller’s buffer.
    Captured(Held),
    /// A zero-capacity destination for checking how renderers handle refused writes.
    #[cfg(test)]
    Full,
}

impl Destination {
    /// Keep the console locked for the entire answer, including its final flush.
    pub(crate) fn write(
        &self,
        body: impl FnOnce(&mut Locked) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        match self {
            Self::Console => body(&mut Locked::Console(anstream::stdout().lock())),
            Self::Captured(buffer) => body(&mut Locked::Captured(Plain::new(buffer.clone()))),
            #[cfg(test)]
            Self::Full => body(&mut Locked::Full(std::io::Cursor::new([]))),
        }
    }

    /// Stream a command's rows to a buffered writer.
    pub(crate) fn stream(&self) -> Stream {
        match self {
            Self::Console => Stream::Console(std::io::BufWriter::new(anstream::stdout())),
            Self::Captured(buffer) => Stream::Captured(Plain::new(buffer.clone())),
            #[cfg(test)]
            Self::Full => Stream::Full(std::io::Cursor::new([])),
        }
    }
}

/// A destination opened after the command successfully computed its rows.
pub(crate) enum Opened {
    /// A local stream with no subprocess to reap.
    Direct(Stream),
    /// Wait for the pager after dropping its input pipe.
    Pager(std::process::Child, Option<Stream>),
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
    pub(crate) fn finish(self) -> std::io::Result<()> {
        if let Self::Pager(mut child, input) = self {
            drop(input);
            let _: std::process::ExitStatus = child.wait()?;
        }
        Ok(())
    }
}

/// A completed answer holds the stdout lock on the caller's thread.
type Locked = Output<anstream::AutoStream<std::io::StdoutLock<'static>>>;

/// Reports use a buffered console and can move to a worker thread.
pub(crate) type Stream = Output<std::io::BufWriter<anstream::AutoStream<std::io::Stdout>>>;

/// Output opened for one answer or report.
pub(crate) enum Output<C> {
    /// The invocation's console writer.
    Console(C),
    /// Plain output captured by the caller.
    Captured(Plain<Held>),
    /// A pager that accepts ANSI styles.
    StyledPager(std::io::BufWriter<std::process::ChildStdin>),
    /// A pager with styles disabled.
    PlainPager(Plain<std::process::ChildStdin>),
    /// Suppressed output.
    Quiet(std::io::Sink),
    /// A writer that refuses every nonempty write.
    #[cfg(test)]
    Full(std::io::Cursor<[u8; 0]>),
}

impl Stream {
    /// Apply the console's resolved style policy to the pager pipe.
    pub(crate) fn pager(input: std::process::ChildStdin, choice: anstream::ColorChoice) -> Self {
        if choice == anstream::ColorChoice::Never {
            Self::PlainPager(Plain::new(input))
        } else {
            Self::StyledPager(std::io::BufWriter::new(input))
        }
    }
}

impl<C: std::io::Write> std::io::Write for Output<C> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Console(out) => out.write(buf),
            Self::Captured(out) => out.write(buf),
            Self::StyledPager(out) => out.write(buf),
            Self::PlainPager(out) => out.write(buf),
            Self::Quiet(out) => out.write(buf),
            #[cfg(test)]
            Self::Full(out) => out.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Console(out) => out.flush(),
            Self::Captured(out) => out.flush(),
            Self::StyledPager(out) => out.flush(),
            Self::PlainPager(out) => out.flush(),
            Self::Quiet(out) => out.flush(),
            #[cfg(test)]
            Self::Full(out) => out.flush(),
        }
    }
}

/// Strip ANSI sequences incrementally, including escapes split across writes.
pub(crate) struct Plain<W: std::io::Write> {
    /// State shared by consecutive writes.
    strip: anstream::adapter::StripBytes,
    /// Coalesce the printable fragments before writing them.
    out: std::io::BufWriter<W>,
}

impl<W: std::io::Write> Plain<W> {
    /// Begin a fresh stream with no pending escape.
    fn new(out: W) -> Self {
        Self {
            strip: anstream::adapter::StripBytes::default(),
            out: std::io::BufWriter::new(out),
        }
    }
}

impl<W: std::io::Write> std::io::Write for Plain<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for text in self.strip.strip_next(buf) {
            self.out.write_all(text)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}

/// Production calls that render a command result.
#[derive(Clone, Copy, Debug)]
pub(crate) enum RenderPoint {
    /// Encode rows, including writes and flush for streamed output. Buffered delivery runs later.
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

impl From<RenderPoint> for instrumentation::PointName {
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
pub(crate) struct RenderSession<I> {
    /// The root's choice of instruments.
    pub(crate) kit: I,
    /// The progress display for this invocation.
    pub(crate) slot: crate::output::progress::ProgressSlot,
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

impl std::io::Write for Held {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
