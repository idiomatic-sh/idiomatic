//! Account for evaluated nodes and retire temporary results.
use crate::steps::types::PlanNodeId;

/// Bookkeeping available to the evaluator, kernels and driver without granting raw slot access.
pub(crate) trait FrameAccountingServicePort {
    /// Count a completed or gated-empty evaluation, recording the node only on its first run.
    fn count_run(&mut self, node: PlanNodeId);
    /// Invalidate restricted results and their stops without marking static last use.
    fn clear_temporary_subgraph(&mut self, nodes: &[PlanNodeId]);
}
