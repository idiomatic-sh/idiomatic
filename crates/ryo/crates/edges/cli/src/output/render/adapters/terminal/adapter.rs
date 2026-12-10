//! Terminal render adapter: styled text on a terminal via the resolved pager (`$PAGER` or `less -FRX`).

use crate::output::pager::{PagerCommand, page_display, page_with};
use crate::output::progress::{ProgressShown, ProgressSlot};
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::Document;

/// Renders answers as terminal text through `pager`, drawing progress into `slot`.
#[derive(Clone, Debug)]
pub(crate) struct TerminalRender {
    /// Run-scoped progress slot.
    slot: ProgressSlot,
    /// Optional resolved terminal pager command (`None` disables paging).
    pager: Option<PagerCommand>,
}

impl TerminalRender {
    /// Builds a terminal render holding `slot` and `pager`.
    #[must_use = "box TerminalRender as a Render"]
    pub(crate) const fn new(slot: ProgressSlot, pager: Option<PagerCommand>) -> Self {
        Self { slot, pager }
    }
}

impl Render for TerminalRender {
    fn answer(&self, answer: &dyn Encoded) -> std::io::Result<()> {
        page_display(self.pager.as_ref(), answer)
    }

    fn write_with(
        &self,
        body: Box<dyn FnOnce(Box<dyn std::io::Write + Send>) + '_>,
    ) -> std::io::Result<()> {
        page_with(self.pager.as_ref(), body)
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
