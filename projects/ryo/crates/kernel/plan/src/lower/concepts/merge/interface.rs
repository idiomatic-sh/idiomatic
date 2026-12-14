//! Normalize marked packs and merge worker bindings into one logical graph.

use super::types::PreparedLogical;
use crate::expansion::types::Steps;
use crate::lower::concepts::intern::types::SharedPlanData;
use crate::lower::concepts::split::types::SplitRuleSteps;
use crate::lower::types::{Plan, RuleEmit, WorkerRule};
use ryo_operators::RuleOrdinal;
use ryo_table::NameText;

/// Bind a merge to the planner's inputs and recorder.
pub(crate) trait MergeSessionsServicePort {
    /// Borrow the configured dependencies for one merge.
    fn session(&self) -> impl MergeServicePort;
}

/// Normalize step storage and share equivalent worker nodes.
pub(crate) trait MergeServicePort {
    /// Normalize a marked pack and retain its keys for later rule rewrites.
    fn normalize_pack(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        shared: &mut SharedPlanData,
    ) -> Vec<Option<NameText<'static>>>;

    /// Normalize after filter pushdown and keep only steps reachable from this rule's emit.
    fn normalize_rewritten_rule(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        keys: &[Option<NameText<'static>>],
        shared: &mut SharedPlanData,
        ordinal: RuleOrdinal,
        emit: &RuleEmit,
    ) -> SplitRuleSteps;

    /// Build the merged graph for worker bindings over the supplied plan.
    fn build_logical_plan<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p>;
}
