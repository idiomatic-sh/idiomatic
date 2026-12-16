//! A decision bound to the active file.
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;

/// Query a node without demanding any of its inputs.
pub trait StopFileServicePort {
    /// Scalar vocabulary of the policy that opened this file.
    type Selection;
    /// Return whether this node is already known empty.
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer;
}
