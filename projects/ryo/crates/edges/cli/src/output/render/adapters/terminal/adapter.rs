//! Terminal render adapter: styled text on a terminal via the resolved pager (`$PAGER` or `less -FRX`).

use crate::output::pager::{PagerCommand, page_display, page_with};
use crate::output::progress::{ProgressShown, ProgressSlot};
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::{Destination, Document};
use crate::output::render::types::{RenderPoint, RenderSession};

/// Renders answers as terminal text through `pager`, drawing progress into `slot`.
#[derive(Clone, Debug)]
pub(crate) struct TerminalRender<I> {
    /// Instrumentation and progress for this invocation.
    context: RenderSession<I>,
    /// Answer destination chosen at composition.
    destination: Destination,
    /// Optional resolved terminal pager command (`None` disables paging).
    pager: Option<PagerCommand>,
}

impl<I> TerminalRender<I> {
    /// Builds a terminal render holding `slot` and `pager`.
    #[must_use = "use TerminalRender as a Render"]
    pub(crate) const fn new(
        kit: I,
        slot: ProgressSlot,
        pager: Option<PagerCommand>,
        destination: Destination,
    ) -> Self {
        Self {
            context: RenderSession { kit, slot },
            destination,
            pager,
        }
    }
}

impl<I: instrumentation::Instruments> Render for TerminalRender<I> {
    fn answer_writer<A>(&self) -> Option<impl FnOnce(&A) -> std::io::Result<()>>
    where
        A: Encoded,
    {
        Some(move |answer: &A| {
            self.context.kit.measure(RenderPoint::Terminal.into(), || {
                page_display(self.pager.as_ref(), &self.destination, answer)
            })
        })
    }

    fn write_with(
        &self,
        body: impl FnOnce(crate::output::render::types::Stream),
    ) -> std::io::Result<()> {
        page_with(self.pager.as_ref(), &self.destination, body)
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
