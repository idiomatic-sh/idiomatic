//! Account for kernel runs and reset temporary subgraphs.

use crate::prepare::types::PlanNodeId;
use ryo_table::Tables;

/// Account for kernel runs and reset temporary subgraphs.
pub(crate) trait WorkerMemo<S: Tables> {
    /// Clear temporary frame slots and cached stop entries for a restricted subgraph without marking
    /// those nodes as statically released, leaving all memo slots unpoisoned for later consumers.
    fn clear_temporary_subgraph(&mut self, nodes: &[PlanNodeId]);
    /// An ordinarily evaluated kernel or a gated-empty step counts as one run; an early stop does not.
    fn counted(&mut self, node: PlanNodeId);
}
