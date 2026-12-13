//! The `judge` port adapter forwarding to `ryo_plan::LowerServicePort::judge`.

use crate::outbound::judge::interface::JudgePort;
use crate::outbound::judge::types::JudgePoint;
use instrumentation::Instruments;
use ryo_plan::{JudgedQuery, LowerServicePort, PlanError};
use ryo_relations::KindVocabularies;
use ryo_ryoql::CheckedQuery;

/// Pass-through adapter bridging `ryo_plan::LowerServicePort::judge` to [`JudgePort`].
///
/// The `validate.validate.judge` measuring point is emitted by `ValidateUseCaseImpl`
/// so every injected `JudgePort` implementation records it once.
#[derive(Debug)]
pub(crate) struct JudgePlanAdapter<L, I> {
    /// Underlying plan lowering collaborator.
    lower: L,
    /// Worker measurements for calls into the concrete service.
    instruments: I,
}

impl<L, I> JudgePlanAdapter<L, I> {
    /// Wraps a plan `LowerServicePort` collaborator and its measurement kit.
    #[must_use = "use the constructed judge adapter as a JudgePort"]
    pub(crate) const fn new(lower: L, kit: I) -> Self {
        Self {
            lower,
            instruments: kit,
        }
    }
}

impl<L: LowerServicePort, I: Instruments> JudgePort for JudgePlanAdapter<L, I> {
    fn judge(
        &self,
        checked: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.instruments
            .measure(JudgePoint::Plan.into(), || self.lower.judge(checked, kinds))
    }
}
