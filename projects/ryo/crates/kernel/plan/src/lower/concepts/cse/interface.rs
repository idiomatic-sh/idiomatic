//! Cse operations for the selected lowering graph.
use crate::lower::concepts::cse::types::WidenPlan;
use crate::lower::concepts::cse::types::WidenedRuleMeta;
use crate::lower::types::Plan;
use crate::lower::types::SchemaResolution;
use crate::lower::types::WorkerRule;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;

/// Build a lightweight `Select(widened, orig_items, Every)` projection over a widened scan node.
pub trait CseServicePort {
    /// Precompute cross-rule projection-widening groups across all `rules` in `build_logical_plan`.
    fn build_widen_plan(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
        rule_metas: &[WidenedRuleMeta],
    ) -> WidenPlan;
    /// Build a lightweight `Select(widened, orig_items, Every)` projection over a widened scan node.
    fn build_wrapper_projection(
        &self,
        orig_select: &SelectArguments,
    ) -> SchemaResolution<OperatorCall>;
}
