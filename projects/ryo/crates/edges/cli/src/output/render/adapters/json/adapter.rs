//! JSON render adapter: one compact JSON document written only when the run ends well.

use crate::output::progress::{ProgressShown, ProgressSlot};
use crate::output::render::interface::{AnswerWriter, Encoded, Render};
use crate::output::render::types::{Destination, Document};
use crate::output::render::types::{RenderPoint, RenderSession};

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
    #[must_use = "box JsonRender as a Render"]
    pub(crate) const fn new(kit: I, slot: ProgressSlot, destination: Destination) -> Self {
        Self {
            context: RenderSession { kit, slot },
            destination,
        }
    }
}

impl<I: instrumentation::Instruments> AnswerWriter for JsonRender<I> {
    fn write_answer(&self, answer: &dyn Encoded) -> std::io::Result<()> {
        self.context.kit.measure(RenderPoint::Json.into(), || {
            self.destination.write(|stdout| {
                answer.json(stdout).and_then(|()| writeln!(stdout))?;
                stdout.flush()
            })
        })
    }
}

impl<I: instrumentation::Instruments> Render for JsonRender<I> {
    fn answer_writer(&self) -> Option<&dyn AnswerWriter> {
        Some(self)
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
        Document::Whole
    }

    fn settle(&self) {
        self.context.slot.settle();
    }
}
