//! Narrow axis domains and mark existence-only traversals.
use super::types::ColumnUse;
use crate::expansion::types::Steps;
use crate::passes::concepts::plan_expressions::types::{ColumnTarget, MarkCount};
use crate::passes::concepts::reachability::types::Worked;
use ryo_operators::steps::types::StepNumber;
/// Narrow axis domains and mark existence-only traversals.
pub trait AxisMarksServicePort: Send + Sync {
    /// Narrow universal `axis(..., direction=child|descendant|deep, domain=tree_children)` steps
    /// when their sole consumer joins `related` against an earlier selective `id: Node` table.
    fn pushdown_axis_domains(&self, steps: &mut Steps) -> MarkCount;
    /// Mark every eligible axis step whose `related` column is never read with `ExistsMark::Marked`.
    fn mark_axes(&self, steps: &mut Steps) -> MarkCount;
    /// Classify whether any consumer of `step` reads `column`.
    fn column_use(
        &self,
        steps: &Steps,
        memo: &mut [Worked],
        step: StepNumber,
        column: ColumnTarget<'_>,
    ) -> ColumnUse;
}
