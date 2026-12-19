//! Internal emptiness proofs over a prepared dependency graph.
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use ryo_table::table::types::CellWord;

/// Keep recursive proof operations private to the stop policy.
pub(crate) trait ProofServicePort {
    /// Inspect an already stored result.
    fn stored_stop(&self, node: PlanNodeId) -> StopAnswer;
    /// Consult this file's memo and evaluate the producer if needed.
    fn known(&mut self, program: &PreparedProgram, node: PlanNodeId, file: CellWord) -> StopAnswer;
    /// Evaluate an uncached predicate without demanding facts.
    fn uncached(
        &mut self,
        program: &PreparedProgram,
        bound: &BoundNode,
        file: CellWord,
    ) -> StopAnswer;
    /// Check the node's upstream requirements recursively.
    fn needs_known(
        &mut self,
        program: &PreparedProgram,
        bound: &BoundNode,
        file: CellWord,
    ) -> StopAnswer;
    /// Check the same requirements using only existing results.
    fn needs_stored(&self, bound: &BoundNode) -> StopAnswer;
}
