//! Quiet render adapter: writes no answer and suppresses progress output.
use crate::output::progress::{ProgressShown, ProgressSlot};
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::{Document, Opened, RenderPoint, RenderSession, Stream};
use instrumentation::Instruments;
use std::io::Result as IoResult;

/// Suppresses stdout answers and progress lines (`--quiet`).
#[derive(Clone, Debug)]
pub(crate) struct QuietRender<I> {
    /// Instrumentation and progress for this invocation.
    context: RenderSession<I>,
}

impl<I> QuietRender<I> {
    /// Builds a quiet render holding `slot`.
    #[must_use = "use QuietRender as a Render"]
    pub(crate) const fn new(kit: I, slot: ProgressSlot) -> Self {
        Self {
            context: RenderSession { kit, slot },
        }
    }
}

impl<I: Instruments> Render for QuietRender<I> {
    fn answer_writer<A>(&self) -> Option<impl FnOnce(&A) -> IoResult<()>>
    where
        A: Encoded,
    {
        self.context
            .kit
            .measure(RenderPoint::Quiet.into(), || None::<fn(&A) -> IoResult<()>>)
    }

    fn open_stream(&self) -> IoResult<Opened> {
        Ok(Opened::Direct(Stream::Quiet(std::io::sink())))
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
