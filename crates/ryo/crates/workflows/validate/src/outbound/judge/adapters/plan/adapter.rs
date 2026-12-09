//! The `judge` port adapter forwarding to `ryo_plan::Lower::judge`.

use crate::outbound::judge::interface::JudgePort;
use instrumentation::Instruments;
use ryo_plan::{JudgedQuery, Lower, PlanError};
use ryo_relations::KindVocabularies;
use ryo_ryoql::CheckedQuery;

/// Pass-through adapter bridging `ryo_plan::Lower::judge` to [`JudgePort`].
///
/// The `validate.validate.judge` measuring point is emitted by `ValidateUseCaseImpl`
/// so every injected `JudgePort` implementation records it once.
#[derive(Debug)]
pub(crate) struct JudgePlanAdapter<L, I> {
    /// Underlying plan lowering collaborator.
    lower: L,
    /// Measurement kit accepted at construction for uniform factory wiring.
    _kit: I,
}

impl<L, I> JudgePlanAdapter<L, I> {
    /// Wraps a plan `Lower` collaborator and its measurement kit.
    #[must_use = "use the constructed judge adapter as a JudgePort"]
    pub(crate) const fn new(lower: L, kit: I) -> Self {
        Self { lower, _kit: kit }
    }
}

impl<L: Lower, I: Instruments> JudgePort for JudgePlanAdapter<L, I> {
    fn judge(
        &self,
        checked: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        self.lower.judge(checked, kinds)
    }
}
