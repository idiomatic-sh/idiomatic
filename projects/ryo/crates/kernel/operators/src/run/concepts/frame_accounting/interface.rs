//! Account for evaluated nodes and retire temporary results.
use crate::run::types::WorkerStorage;
use crate::steps::types::PlanNodeId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bookkeeping available to the evaluator, kernels and driver without granting raw slot access.
pub(crate) trait FrameAccountingServicePort: Tables + Sized {
    /// Count a completed or gated-empty evaluation, recording the node only on its first run.
    fn count_run(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
    );
    /// Invalidate restricted results and their stops without marking static last use.
    fn clear_temporary_subgraph(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        nodes: &[PlanNodeId],
    );
}
