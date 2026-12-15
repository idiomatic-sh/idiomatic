//! The `judge` port adapter forwarding to `ryo_plan::lower::interface::LowerServicePort::judge`.

use crate::outbound::judge::interface::JudgeOutboundPort;
use crate::outbound::judge::types::JudgePoint;
use instrumentation::Instruments;
use ryo_plan::{lower::errors::PlanError, lower::types::JudgedQuery};
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::CheckedQuery;

/// Pass-through adapter bridging `ryo_plan::lower::interface::LowerServicePort::judge` to [`JudgeOutboundPort`].
///
/// The `validate.validate.judge` measuring point is emitted by the validator
/// so every injected `JudgeOutboundPort` implementation records it once.
#[derive(Debug)]
pub(super) struct JudgePlanAdapter<L, I> {
    /// Worker's bound judgment operation.
    judge: L,
    /// Worker measurements for calls into the concrete service.
    instruments: I,
}

impl<L, I> JudgePlanAdapter<L, I> {
    /// Bind one judgment operation to the adapter's recorder.
    #[must_use = "use the constructed judge adapter as a JudgeOutboundPort"]
    pub(super) const fn new(judge: L, kit: I) -> Self {
        Self {
            judge,
            instruments: kit,
        }
    }
}

impl<
    L: Fn(&CheckedQuery, &KindVocabularies) -> Result<JudgedQuery, PlanError> + Send + Sync,
    I: Instruments,
> JudgeOutboundPort for JudgePlanAdapter<L, I>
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
