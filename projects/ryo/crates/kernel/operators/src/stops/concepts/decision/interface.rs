//! Recursion stays internal to the stop decision.
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use ryo_table::table::types::CellWord;

/// Apply the stop rules to an admitted node in the open file.
pub(super) trait DecisionServicePort {
    /// Consult stored rows and memoized answers before descending.
    fn known(&mut self, program: &PreparedProgram, node: PlanNodeId, file: CellWord) -> StopAnswer;
    /// Check a node without a current answer.
    fn uncached(
        &mut self,
        program: &PreparedProgram,
        bound: &BoundNode,
        file: CellWord,
    ) -> StopAnswer;
    /// Follow the dependency rule attached to the node.
    fn needs_known(
        &mut self,
        program: &PreparedProgram,
        bound: &BoundNode,
        file: CellWord,
    ) -> StopAnswer;
    /// Inspect only producers with a published result.
    fn needs_stored(&self, bound: &BoundNode) -> StopAnswer;
    /// Record an answer in the active epoch.
    fn cache_known(&mut self, node: PlanNodeId, decision: StopAnswer);
}
