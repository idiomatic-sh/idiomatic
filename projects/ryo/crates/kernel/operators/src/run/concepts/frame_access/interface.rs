//! Private frame loans for worker operations.
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// A worker can lend its frame internally without exposing mutable storage at the crate boundary.
pub(crate) trait FrameAccessServicePort<S: WorkerTablesServicePort> {
    /// Read retained state without transferring any table.
    fn active(&self) -> &FileBuffers<S>;
    /// Exclusively borrow the active frame.
    fn active_mut(&mut self) -> &mut FileBuffers<S>;
}
