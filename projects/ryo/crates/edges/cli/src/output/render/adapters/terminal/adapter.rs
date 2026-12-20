//! Terminal render adapter: styled text on a terminal via the resolved pager (`$PAGER` or `less -FRX`).
use crate::output::pager;
use crate::output::pager::PagerCommand;
use crate::output::progress::{ProgressMode, ProgressSlotServicePort};
use crate::output::render::interface::RenderOutboundPort;
use crate::output::render::types::{
    AnswerForm, DestinationServicePort, Document, EncodedAnswer, Opened, RenderPoint,
    RenderSession, Stream,
};
use instrumentation::Instruments;
use std::io::{Error as IoError, ErrorKind, Result as IoResult};

/// Renders answers as terminal text through `pager`, drawing progress into `slot`.
#[derive(Clone, Debug)]
pub(crate) struct RenderTerminalAdapter<I, P, D> {
    /// Instrumentation and progress for this invocation.
    context: RenderSession<I, P>,
    /// Answer destination chosen at composition.
    destination: D,
    /// Optional resolved terminal pager command (`None` disables paging).
    pager: Option<PagerCommand>,
}

impl<I, P, D> RenderTerminalAdapter<I, P, D> {
    /// Builds a terminal render holding `slot` and `pager`.
    #[must_use = "use RenderTerminalAdapter as a RenderOutboundPort"]
    pub(crate) const fn new(kit: I, slot: P, pager: Option<PagerCommand>, destination: D) -> Self {
        Self {
            context: RenderSession { kit, slot },
            destination,
            pager,
        }
    }
}

impl<I: Instruments, P: ProgressSlotServicePort, D: DestinationServicePort> RenderOutboundPort
    for RenderTerminalAdapter<I, P, D>
{
    fn answer_form(&self) -> AnswerForm {
        AnswerForm::Text
    }

    fn write_answer(&self, answer: IoResult<EncodedAnswer>) -> IoResult<()> {
        self.context.kit.measure(RenderPoint::Terminal.into(), || {
            let EncodedAnswer::Text(text) = answer? else {
                return Err(IoError::new(
                    ErrorKind::InvalidInput,
                    "expected text answer",
                ));
            };
            match pager::open_pager(self.pager.as_ref(), self.destination.pager_target())? {
                Some((child, choice)) => pager::write_pager(child, choice, &text),
                None => self.destination.write_bytes(text.as_bytes()),
            }
        })
    }

    fn open_stream(&self) -> IoResult<Opened> {
        match pager::open_pager(self.pager.as_ref(), self.destination.pager_target())? {
            Some((mut child, choice)) => {
                let input = child.stdin.take().map(|pipe| Stream::pager(pipe, choice));
                Ok(Opened::Pager(child, input))
            }
            None => Ok(Opened::Direct(self.destination.stream())),
        }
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
