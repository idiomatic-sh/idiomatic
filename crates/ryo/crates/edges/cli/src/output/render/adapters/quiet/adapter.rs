//! Quiet render adapter: writes no answer and suppresses progress output.

use crate::output::progress::ProgressSlot;
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::{Document, ProgressShown};

/// Suppresses stdout answers and progress lines (`--quiet`).
#[derive(Clone, Debug)]
pub(crate) struct QuietRender {
    /// Run-scoped progress slot settled if anything was drawn before quiet took effect.
    slot: ProgressSlot,
}

impl QuietRender {
    /// Builds a quiet render holding `slot`.
    #[must_use = "box QuietRender as a Render"]
    pub(crate) const fn new(slot: ProgressSlot) -> Self {
        Self { slot }
    }
}

impl Render for QuietRender {
    fn answer(&self, _answer: &dyn Encoded) -> std::io::Result<()> {
        Ok(())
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
        self.slot.settle();
    }
}
