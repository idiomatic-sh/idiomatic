//! Persist completed outputs in their declared scope.
use crate::prepare::types::StepScope;
use crate::run::types::Publication;
use crate::steps::types::PlanNodeId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Write within a single borrowed worker frame.
pub trait PublicationSessionServicePort<S: Tables> {
    /// Keep the node result in its declared scope.
    /// Overwriting an already-populated slot (e.g. a worklist re-seed) advances `known_epoch` in O(1).
    fn install(&mut self, node: PlanNodeId, publication: Publication<S::Table>, scope: StepScope);
}
