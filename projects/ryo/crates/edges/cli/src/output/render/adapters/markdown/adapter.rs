//! Markdown render adapter: plain text with ANSI styles stripped.

use crate::output::progress::{ProgressShown, ProgressSlot};
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::{Destination, Document};
use crate::output::render::types::{RenderPoint, RenderSession};

/// Renders answers as unstyled markdown text, drawing progress into `slot`.
#[derive(Clone, Debug)]
pub(crate) struct MarkdownRender<I> {
    /// Instrumentation and progress for this invocation.
    context: RenderSession<I>,
    /// Answer destination chosen at composition.
    destination: Destination,
}

impl<I> MarkdownRender<I> {
    /// Builds a markdown render holding `slot`.
    #[must_use = "box MarkdownRender as a Render"]
    pub(crate) const fn new(kit: I, slot: ProgressSlot, destination: Destination) -> Self {
        Self {
            context: RenderSession { kit, slot },
            destination,
        }
    }

    /// Strips any ANSI style escapes from `answer`'s display text.
    #[must_use = "write the stripped markdown text to stdout"]
    pub(crate) fn strip(answer: &dyn std::fmt::Display) -> String {
        anstream::adapter::strip_str(&answer.to_string()).to_string()
    }
}

impl<I: instrumentation::Instruments> Render for MarkdownRender<I> {
    fn answer(&self, answer: &dyn Encoded) -> std::io::Result<()> {
        self.context.kit.measure(RenderPoint::Markdown.into(), || {
            self.destination.write(|stdout| {
                stdout.write_all(Self::strip(answer).as_bytes())?;
                stdout.flush()
            })
        })
    }

    fn write_with(
        &self,
        body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>,
    ) -> std::io::Result<()> {
        self.destination.stream(body);
        Ok(())
    }

    fn progress_shown(&self) -> ProgressShown {
        ProgressShown::Drawn(self.context.slot.clone())
    }

    fn document(&self) -> Document {
        Document::Lines
    }

    fn settle(&self) {
        self.context.slot.settle();
    }
}
