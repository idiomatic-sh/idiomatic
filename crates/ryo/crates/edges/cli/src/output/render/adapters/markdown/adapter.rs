//! Markdown render adapter: plain text with ANSI styles stripped.

use std::io::Write as _;

use crate::output::progress::ProgressSlot;
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::{Document, ProgressShown};

/// Renders answers as unstyled markdown text, drawing progress into `slot`.
#[derive(Clone, Debug)]
pub(crate) struct MarkdownRender {
    /// Run-scoped progress slot.
    slot: ProgressSlot,
}

impl MarkdownRender {
    /// Builds a markdown render holding `slot`.
    #[must_use = "box MarkdownRender as a Render"]
    pub(crate) const fn new(slot: ProgressSlot) -> Self {
        Self { slot }
    }

    /// Strips any ANSI style escapes from `answer`'s display text.
    #[must_use = "write the stripped markdown text to stdout"]
    pub(crate) fn strip(answer: &dyn std::fmt::Display) -> String {
        anstream::adapter::strip_str(&answer.to_string()).to_string()
    }
}

impl Render for MarkdownRender {
    fn answer(&self, answer: &dyn Encoded) -> std::io::Result<()> {
        let mut stdout = anstream::stdout().lock();
        stdout.write_all(Self::strip(answer).as_bytes())?;
        stdout.flush()
    }

    fn write_with(
        &self,
        body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>,
    ) -> std::io::Result<()> {
        body(Box::new(std::io::BufWriter::new(anstream::stdout())));
        Ok(())
    }

    fn progress_shown(&self) -> ProgressShown {
        ProgressShown::Drawn(self.slot.clone())
    }

    fn document(&self) -> Document {
        Document::Lines
    }

    fn settle(&self) {
        self.slot.settle();
    }
}
