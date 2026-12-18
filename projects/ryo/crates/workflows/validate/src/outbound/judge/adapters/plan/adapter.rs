//! The `judge` port adapter forwarding to `ryo_plan::lower::interface::LowerServicePort::judge`.

use crate::outbound::judge::interface::JudgeOutboundPort;
use crate::outbound::judge::types::JudgePoint;
use instrumentation::Instruments;
use ryo_plan::{lower::errors::PlanError, lower::types::JudgedQuery};
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::check::types::CheckedQuery;

/// Pass-through adapter bridging `ryo_plan::lower::interface::LowerServicePort::judge` to [`JudgeOutboundPort`].
///
/// The `validate.validate.judge` measuring point is emitted by the validator
/// so every injected `JudgeOutboundPort` implementation records it once.
#[derive(Debug)]
pub(super) struct JudgePlanAdapter<J, I> {
    /// Worker's bound judgment operation.
    judge: J,
    /// Worker measurements for calls into the bound operation.
    instruments: I,
}

impl<J, I> JudgePlanAdapter<J, I> {
    /// Bind one judgment operation to the adapter's recorder.
    #[must_use = "use the constructed judge adapter as a JudgeOutboundPort"]
    pub(super) const fn new(judge: J, kit: I) -> Self {
        Self {
            judge,
            instruments: kit,
        }
    }
}

impl<
    J: Fn(&CheckedQuery, &KindVocabularies) -> Result<JudgedQuery, PlanError> + Send + Sync,
    I: Instruments,
> JudgeOutboundPort for JudgePlanAdapter<J, I>
{
    fn judge(
        &self,
        checked: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.instruments
            .measure(JudgePoint::Plan.into(), || (self.judge)(checked, kinds))
    }
}
