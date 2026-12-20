//! Markdown render adapter: plain text with ANSI styles stripped.
use crate::output::progress::{ProgressMode, ProgressSlotServicePort};
use crate::output::render::interface::RenderOutboundPort;
use crate::output::render::types::{
    AnswerForm, DestinationServicePort, Document, EncodedAnswer, Opened, RenderPoint, RenderSession,
};
use instrumentation::Instruments;
use std::io::{Error as IoError, ErrorKind, Result as IoResult};

/// Renders answers as unstyled markdown text, drawing progress into `slot`.
#[derive(Clone, Debug)]
pub(crate) struct RenderMarkdownAdapter<I, P, D> {
    /// Instrumentation and progress for this invocation.
    context: RenderSession<I, P>,
    /// Answer destination chosen at composition.
    destination: D,
}

impl<I, P, D> RenderMarkdownAdapter<I, P, D> {
    /// Builds a markdown render holding `slot`.
    #[must_use = "use RenderMarkdownAdapter as a RenderOutboundPort"]
    pub(crate) const fn new(kit: I, slot: P, destination: D) -> Self {
        Self {
            context: RenderSession { kit, slot },
            destination,
        }
    }
}

impl<I: Instruments, P: ProgressSlotServicePort, D: DestinationServicePort> RenderOutboundPort
    for RenderMarkdownAdapter<I, P, D>
{
    fn answer_form(&self) -> AnswerForm {
        AnswerForm::Text
    }

    fn write_answer(&self, answer: IoResult<EncodedAnswer>) -> IoResult<()> {
        self.context.kit.measure(RenderPoint::Markdown.into(), || {
            let EncodedAnswer::Text(text) = answer? else {
                return Err(IoError::new(
                    ErrorKind::InvalidInput,
                    "expected text answer",
                ));
            };
            let stripped = anstream::adapter::strip_str(&text).to_string();
            self.destination.write_bytes(stripped.as_bytes())
        })
    }

    fn open_stream(&self) -> IoResult<Opened> {
        Ok(Opened::Direct(self.destination.plain_stream()))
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
        Document::Lines
    }

    fn settle(&self) {
        self.context.slot.settle();
    }
}
