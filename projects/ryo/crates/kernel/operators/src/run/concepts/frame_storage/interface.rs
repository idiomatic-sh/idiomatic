//! Manage the lifetime of file slots and request constants.
use crate::run::schema::SlotReplacement;
use crate::run::types::FrameSlot;
use crate::run::types::{NodeTable, TableHandle};
use crate::steps::types::PlanNodeId;

/// Replace frame slots and release owned tables through this worker's selected store.
pub(crate) trait FrameStorageServicePort {
    /// Owned or lent table handle accepted by the selected store.
    type Table;
    /// Invalidate memoized stop answers without releasing the retained slots.
    fn clear_known(self);
    /// Evict a node only if it still owns its slot, returning owned tables to this worker.
    fn release_frame_slot(self, node: PlanNodeId);
    /// Sparsely release only the physical file-local frame slots written during the current file,
    /// keeping the `frame` buffer intact to avoid per-file full-length clears and resizes.
    fn clear_dirty(self);
    /// Release saved file tables when their restoration guard was abandoned.
    fn discard_suspended(self);
    /// Return uniquely owned request-wide constant storage to this worker.
    fn clear_constants(self);
    /// Replace one file-local frame entry at physical `slot` and record it in `dirty` at most once per file.
    fn replace_frame(
        self,
        slot: FrameSlot,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement;
    /// Replace one request-wide constant without stranding the previous table.
    fn replace_constant(
        self,
        node: PlanNodeId,
        value: NodeTable<TableHandle<Self::Table>>,
    ) -> SlotReplacement;
}
