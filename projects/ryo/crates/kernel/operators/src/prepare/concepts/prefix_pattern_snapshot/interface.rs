//! Persistent representation of compiled tree patterns.
use crate::prepare::concepts::prefix::types::PrefixCondition;
use crate::prepare::concepts::prefix::types::TreePattern;
use crate::prepare::concepts::prefix_snapshot::types::PrefixConditionSnapshot;
use crate::prepare::concepts::prefix_snapshot::types::TreePatternSnapshot;
use crate::prepare::concepts::snapshot::types::PreparedRestoreFault;
use ryo_table::table::types::Count;

/// Extract pattern registers, probes, and witness checks.
pub trait PrefixPatternSnapshotServicePort {
    /// Preserve all compiled anchor and traversal plans.
    fn snap_tree_pattern(&self, pat: &TreePattern) -> TreePatternSnapshot;

    /// Persist a matcher condition.
    fn snap_condition(&self, cond: &PrefixCondition) -> PrefixConditionSnapshot;
    /// Validate predicates referenced by a condition.
    ///
    /// # Errors
    /// Rejects conditions with invalid predicate references.
    fn restore_condition(
        &self,
        cond: PrefixConditionSnapshot,
        pred_count: Count,
    ) -> Result<PrefixCondition, PreparedRestoreFault>;
    /// Validate register and matcher references.
    ///
    /// # Errors
    /// Rejects invalid register, predicate or matcher references.
    fn restore_tree_pattern(
        &self,
        pat: TreePatternSnapshot,
        pred_count: Count,
        matcher_count: Count,
    ) -> Result<TreePattern, PreparedRestoreFault>;
}
