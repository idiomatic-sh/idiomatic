//! Worker bookkeeping.
use crate::steps::types::PlanNodeId;

/// Internal bookkeeping performed only by the active evaluation.
pub(crate) trait FrameAccountingServicePort {
    /// An ordinarily evaluated kernel or a gated-empty step counts as one run; an early stop does not.
    fn counted(&mut self, node: PlanNodeId);
    /// Clear temporary frame slots and cached stop entries for a restricted subgraph without marking
    /// those nodes as statically released, leaving all memo slots unpoisoned for later consumers.
    fn clear_temporary_subgraph(&mut self, nodes: &[PlanNodeId]);
}
