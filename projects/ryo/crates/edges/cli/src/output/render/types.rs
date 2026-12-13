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
        body: impl FnOnce(&mut dyn std::io::Write) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        match self {
            #[cfg(test)]
            Self::Full => body(&mut std::io::Cursor::new([])),
            Self::Console => body(&mut anstream::stdout().lock()),
            Self::Captured(buffer) => {
                let mut held = buffer.clone();
                let sink: &mut dyn std::io::Write = &mut held;
                body(&mut anstream::AutoStream::new(
                    sink,
                    anstream::ColorChoice::Never,
                ))
            }
        }
    }

    /// Stream a command's rows to a buffered writer.
    pub(crate) fn stream(&self, body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>) {
        match self {
            #[cfg(test)]
            Self::Full => body(Box::new(std::io::Cursor::new([]))),
            Self::Console => body(Box::new(std::io::BufWriter::new(anstream::stdout()))),
            Self::Captured(buffer) => {
                let sink: Box<dyn std::io::Write + Send> = Box::new(buffer.clone());
                body(Box::new(std::io::BufWriter::new(
                    anstream::AutoStream::new(sink, anstream::ColorChoice::Never),
                )));
            }
        }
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

/// The bytes a run writes while it works, held to be written when it ends well: a run that stops on
/// the way leaves stdout without a prefix of a document.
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
