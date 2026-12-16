//! Access to one selected worker's storage while an operation is active.
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Only the owner and bound operations may change frame bookkeeping.
pub(crate) trait FrameAccessServicePort {
    /// Table handles and allocation pool belong to this store.
    type Store: WorkerTablesServicePort;
    /// Reborrow the current frame, keeping the worker's choice of store and scratch together.
    fn frame_state(&mut self) -> &mut FileBuffers<Self::Store>;
}
