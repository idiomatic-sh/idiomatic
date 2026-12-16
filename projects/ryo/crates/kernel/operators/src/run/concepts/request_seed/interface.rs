//! Publication of request seeds on an exclusive frame loan.
use crate::steps::types::PlanNodeId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Install one owned table and invalidate dependent stop decisions.
pub(in crate::run) trait RequestSeedServicePort<S: WorkerTablesServicePort> {
    /// Replace the request table for this node without exposing the store.
    fn publish(self, node: PlanNodeId, value: S::Table);
}
