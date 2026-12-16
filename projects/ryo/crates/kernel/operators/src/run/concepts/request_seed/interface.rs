//! Publication of request seeds on an exclusive frame loan.
use crate::steps::types::PlanNodeId;
use ryo_table::table::types::WordMap;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Install request data on the selected worker without exposing mutable storage.
pub(in crate::run) trait RequestSeedServicePort<S: WorkerTablesServicePort> {
    /// Replace the request table for this node without exposing the store.
    fn publish(self, node: PlanNodeId, value: S::Table);
    /// Finish a dictionary publication on a checked, vacant slot.
    fn publish_words(self, slot: &S::Validated, map: WordMap);
}
