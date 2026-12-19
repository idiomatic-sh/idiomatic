//! Merge operations.
use crate::expansion::types::RuleEmit;
use crate::expansion::types::Steps;
use crate::lower::types::MergeKeys;
use crate::lower::types::Plan;
use crate::lower::types::PreparedLogical;
use crate::lower::types::SharedPlanData;
use crate::lower::types::SplitRuleSteps;
use crate::lower::types::WorkerRule;
use ryo_operators::prepare::types::RuleOrdinal;

/// Normalize step storage and share equivalent worker nodes.
pub trait MergeServicePort {
    /// Normalize a marked pack and retain its keys for later rule rewrites.
    fn normalize_pack(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        shared: &mut SharedPlanData,
    ) -> MergeKeys;

    /// Normalize after filter pushdown and keep only steps reachable from this rule's emit.
    fn normalize_rewritten_rule(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        keys: &MergeKeys,
        shared: &mut SharedPlanData,
        ordinal: RuleOrdinal,
        emit: &RuleEmit,
    ) -> SplitRuleSteps;

    /// Build the merged graph for worker bindings over the supplied plan.
    fn build_logical_plan<'p>(&self, plan: &'p Plan, rules: &[WorkerRule]) -> PreparedLogical<'p>;
}

/// Policies selected by the caller for a logical graph merge.
#[derive(Debug)]
pub struct MergePasses<B, W, A, U, S> {
    /// Resolve native relations for each worker.
    pub bases: B,
    /// Find scans that can share a projection.
    pub widening: W,
    /// Share equal expressions.
    pub interner: A,
    /// Eliminate redundant projections.
    pub projections: U,
    /// Extract only reachable steps after rewriting.
    pub split: S,
}
