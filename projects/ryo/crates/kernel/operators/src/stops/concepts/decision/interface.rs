//! Check for a stop in the active worker frame.
use crate::prepare::types::PreparedProgram;
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;

/// A probe bound to one worker and its open file.
pub trait DecisionServicePort {
    /// Determine whether the requested node is already known empty.
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer;
}
