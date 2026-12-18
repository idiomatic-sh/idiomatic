//! What the `judge` port asks of planning: lowering, kind checks, and step counts.

use ryo_plan::{lower::errors::PlanError, lower::types::JudgedQuery};
use ryo_relations::description::types::KindVocabularies;
use ryo_ryoql::check::types::CheckedQuery;

/// What validate needs from the plan: lowering, the kind check, and the step count.
pub(crate) trait JudgeOutboundPort: Send + Sync {
    /// Lowers the checked query and checks its kinds against `kinds`; returns step count and headings, or refusal.
    ///
    /// # Errors
    ///
    /// Returns [`PlanError`] when typed checks, lowering, admission, emit presence, or kind checks fail.
    fn judge(
        &self,
        checked: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError>;
}
