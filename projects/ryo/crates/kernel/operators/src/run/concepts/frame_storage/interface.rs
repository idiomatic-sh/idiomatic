//! Manage the lifetime of file slots and request constants.
use crate::run::schema::SlotReplacement;
use crate::run::types::{FrameSlot, WorkerStorage};
use crate::run::types::{NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Replace frame slots and release owned tables through this worker's selected store.
pub(in crate::run) trait FrameStorageServicePort: Tables + Sized {
    /// Invalidate memoized stop answers without releasing the retained slots.
    fn clear_known(&mut self, state: &mut WorkerStorage<Self::Table, Self::Prepared>);
    /// Evict a node only if it still owns its slot, returning owned tables to this worker.
    fn release_frame_slot(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
    );
    /// Sparsely release only the physical file-local frame slots written during the current file,
    /// keeping the `frame` buffer intact to avoid per-file full-length clears and resizes.
    fn clear_dirty(&mut self, state: &mut WorkerStorage<Self::Table, Self::Prepared>);
    /// Return uniquely owned request-wide constant storage to this worker.
    fn clear_constants(&mut self, state: &mut WorkerStorage<Self::Table, Self::Prepared>);
    /// Replace one file-local frame entry at physical `slot` and record it in `dirty` at most once per file.
    fn replace_frame(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        slot: FrameSlot,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement;
    /// Replace one request-wide constant without stranding the previous table.
    fn replace_constant(
        &mut self,
        state: &mut WorkerStorage<Self::Table, Self::Prepared>,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement;
}
