//! Quiet render adapter: writes no answer and suppresses progress output.
use crate::output::progress::{ProgressMode, ProgressSlotServicePort};
use crate::output::render::interface::RenderOutboundPort;
use crate::output::render::types::{
    AnswerForm, Document, EncodedAnswer, Opened, RenderPoint, RenderSession, Stream,
};
use instrumentation::Instruments;
use std::io::Result as IoResult;

/// Suppresses stdout answers and progress lines (`--quiet`).
#[derive(Clone, Debug)]
pub(crate) struct RenderQuietAdapter<I, P> {
    /// Instrumentation and progress for this invocation.
    context: RenderSession<I, P>,
}

impl<I, P> RenderQuietAdapter<I, P> {
    /// Builds a quiet render holding `slot`.
    #[must_use = "use RenderQuietAdapter as a RenderOutboundPort"]
    pub(crate) const fn new(kit: I, slot: P) -> Self {
        Self {
            context: RenderSession { kit, slot },
        }
    }
}

impl<I: Instruments, P: ProgressSlotServicePort> RenderOutboundPort for RenderQuietAdapter<I, P> {
    fn answer_form(&self) -> AnswerForm {
        AnswerForm::None
    }

    fn write_answer(&self, answer: IoResult<EncodedAnswer>) -> IoResult<()> {
        self.context.kit.measure(RenderPoint::Quiet.into(), || {
            let _suppressed: EncodedAnswer = answer?;
            Ok(())
        })
    }

    fn open_stream(&self) -> IoResult<Opened> {
        Ok(Opened::Direct(Stream::quiet()))
    }

    fn progress_mode(&self) -> ProgressMode {
        ProgressMode::Silent
    }

    fn install_progress(&self) -> crate::output::render::types::ProgressGuard {
        crate::output::render::types::ProgressGuard::from(
            self.context.slot.install(self.progress_mode()),
        )
    }

    fn document(&self) -> Document {
        Document::Lines
    }

    fn settle(&self) {
        self.context.slot.settle();
    }
}
