//! JSON render adapter: one compact JSON document written only when the run ends well.
use crate::output::progress::{ProgressMode, ProgressSlotServicePort};
use crate::output::render::interface::RenderOutboundPort;
use crate::output::render::types::{
    AnswerForm, DestinationServicePort, Document, EncodedAnswer, Opened, RenderPoint, RenderSession,
};
use instrumentation::Instruments;
use std::io::{Error as IoError, ErrorKind, Result as IoResult};

/// Renders answers as compact JSON documents, drawing progress into `slot`.
#[derive(Clone, Debug)]
pub(crate) struct RenderJsonAdapter<I, P, D> {
    /// Instrumentation and progress for this invocation.
    context: RenderSession<I, P>,
    /// Answer destination chosen at composition.
    destination: D,
}

impl<I, P, D> RenderJsonAdapter<I, P, D> {
    /// Builds a JSON render holding `slot`.
    #[must_use = "use RenderJsonAdapter as a RenderOutboundPort"]
    pub(crate) const fn new(kit: I, slot: P, destination: D) -> Self {
        Self {
            context: RenderSession { kit, slot },
            destination,
        }
    }
}

impl<I: Instruments, P: ProgressSlotServicePort, D: DestinationServicePort> RenderOutboundPort
    for RenderJsonAdapter<I, P, D>
{
    fn answer_form(&self) -> AnswerForm {
        AnswerForm::Json
    }

    fn write_answer(&self, answer: IoResult<EncodedAnswer>) -> IoResult<()> {
        self.context.kit.measure(RenderPoint::Json.into(), || {
            let EncodedAnswer::Json(json) = answer? else {
                return Err(IoError::new(
                    ErrorKind::InvalidInput,
                    "expected JSON answer",
                ));
            };
            let mut encoded = Vec::with_capacity(json.len().saturating_add(1));
            encoded.extend_from_slice(json.as_bytes());
            encoded.push(b'\n');
            self.destination.write_bytes(&encoded)
        })
    }

    fn open_stream(&self) -> IoResult<Opened> {
        Ok(Opened::Direct(self.destination.stream()))
    }

    fn progress_mode(&self) -> ProgressMode {
        ProgressMode::Drawn
    }

    fn install_progress(&self) -> crate::output::render::types::ProgressGuard {
        crate::output::render::types::ProgressGuard::from(
            self.context.slot.install(self.progress_mode()),
        )
    }

    fn document(&self) -> Document {
        Document::Whole
    }

    fn settle(&self) {
        self.context.slot.settle();
    }
}
