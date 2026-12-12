//! Quiet render adapter: writes no answer and suppresses progress output.

use crate::output::progress::{ProgressShown, ProgressSlot};
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::Document;
use crate::output::render::types::{RenderPoint, RenderSession};

/// Suppresses stdout answers and progress lines (`--quiet`).
#[derive(Clone, Debug)]
pub(crate) struct QuietRender<I> {
    /// Instrumentation and progress for this invocation.
    context: RenderSession<I>,
}

impl<I> QuietRender<I> {
    /// Builds a quiet render holding `slot`.
    #[must_use = "box QuietRender as a Render"]
    pub(crate) const fn new(kit: I, slot: ProgressSlot) -> Self {
        Self {
            context: RenderSession { kit, slot },
        }
    }
}

impl<I: instrumentation::Instruments> Render for QuietRender<I> {
    fn answer(&self, _answer: &dyn Encoded) -> std::io::Result<()> {
        self.context
            .kit
            .measure(RenderPoint::Quiet.into(), || Ok(()))
    }

    fn write_with(
        &self,
        body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>,
    ) -> std::io::Result<()> {
        body(Box::new(std::io::sink()));
        Ok(())
    }

    fn progress_shown(&self) -> ProgressShown {
        ProgressShown::Silent
    }

    fn document(&self) -> Document {
        Document::Lines
    }

    fn settle(&self) {
        self.context.slot.settle();
    }
}
