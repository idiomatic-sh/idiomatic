//! The `judge` port adapter forwarding to `ryo_plan::Lower::judge` with injected instrumentation.

use super::types::JudgePoint;
use crate::outbound::judge::interface::JudgePort;
use instrumentation::{Instruments, PointName};
use ryo_plan::{JudgedQuery, Lower, PlanError};
use ryo_relations::KindVocabularies;
use ryo_ryoql::CheckedQuery;

/// Metered adapter bridging `ryo_plan::Lower::judge` to [`JudgePort`].
#[derive(Debug)]
pub(crate) struct JudgePlanAdapter<L, I> {
    /// Underlying plan lowering collaborator.
    lower: L,
    /// Injected measurement kit.
    kit: I,
}

impl<L, I> JudgePlanAdapter<L, I> {
    /// Wraps a plan `Lower` collaborator and its measurement kit.
    #[must_use = "use the constructed judge adapter as a JudgePort"]
    pub(crate) const fn new(lower: L, kit: I) -> Self {
        Self { lower, kit }
    }
}

impl<L: Lower, I: Instruments> JudgePort for JudgePlanAdapter<L, I> {
    fn judge(
        &self,
        checked: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        let start = self.kit.enter(PointName::from(JudgePoint::Judge));
        let answer = self.lower.judge(checked, kinds);
        self.kit.leave(start, &[]);
        answer
    }
}
