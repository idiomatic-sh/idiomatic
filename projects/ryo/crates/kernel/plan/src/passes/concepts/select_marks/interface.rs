//! Flatten nested unions and mark semijoins and counted selects.
use crate::expansion::types::Steps;
use crate::passes::concepts::plan_expressions::types::MarkCount;
/// Flatten nested unions and mark semijoins and counted selects.
pub(crate) trait SelectMarksServicePort: Send + Sync {
    /// Flatten associative single-consumer `Union` chains into N-ary unions and deduplicate inputs.
    fn flatten_unions(&self, steps: &mut Steps) -> MarkCount;
    /// Mark every eligible two-source select as a semijoin.
    fn mark_semijoins(&self, steps: &mut Steps);
    /// Mark every eligible select feeding a non-distinct `group-count` as counted.
    fn mark_counts(&self, steps: &mut Steps) -> MarkCount;
}
