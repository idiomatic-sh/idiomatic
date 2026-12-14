//! JSON render adapter: one compact JSON document written only when the run ends well.

use crate::output::progress::{ProgressShown, ProgressSlot};
use crate::output::render::interface::{Encoded, Render};
use crate::output::render::types::{Destination, Document};
use crate::output::render::types::{RenderPoint, RenderSession};
use std::io::Write as _;

/// Renders answers as compact JSON documents, drawing progress into `slot`.
#[derive(Clone, Debug)]
pub(crate) struct JsonRender<I> {
    /// Instrumentation and progress for this invocation.
    context: RenderSession<I>,
    /// Answer destination chosen at composition.
    destination: Destination,
}

impl<I> JsonRender<I> {
    /// Builds a JSON render holding `slot`.
    #[must_use = "use JsonRender as a Render"]
    pub(crate) const fn new(kit: I, slot: ProgressSlot, destination: Destination) -> Self {
        Self {
            context: RenderSession { kit, slot },
            destination,
        }
    }
}

impl<I: instrumentation::Instruments> Render for JsonRender<I> {
    fn answer_writer<A>(&self) -> Option<impl FnOnce(&A) -> std::io::Result<()>>
    where
        A: Encoded,
    {
        Some(move |answer: &A| {
            self.context.kit.measure(RenderPoint::Json.into(), || {
                self.destination.write(|stdout| {
                    answer.json(stdout).and_then(|()| writeln!(stdout))?;
                    stdout.flush()
                })
            })
        })
    }

    fn open_stream(&self) -> std::io::Result<crate::output::render::types::Opened> {
        Ok(crate::output::render::types::Opened::Direct(
            self.destination.stream(),
        ))
    }

    fn progress_shown(&self) -> ProgressShown {
        ProgressShown::Drawn(self.context.slot.clone())
    }

    fn document(&self) -> Document {
        Document::Whole
    }

    fn settle(&self) {
        self.context.slot.settle();
    }
}
