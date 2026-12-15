//! Persist completed outputs in their declared scope.
use crate::prepare::types::StepScope;
use crate::run::types::{FileBuffers, NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Store a worker result in its request or file frame.
pub(crate) trait EvaluateServicePort {
    /// Keep the node result in its declared scope.
    /// Overwriting an already-populated slot (e.g. a worklist re-seed) advances `known_epoch` in O(1).
    fn install<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        node: PlanNodeId,
        value: NodeTable<TableHandle<S::Table>>,
        scope: StepScope,
    ) where
        S: Tables;
}
