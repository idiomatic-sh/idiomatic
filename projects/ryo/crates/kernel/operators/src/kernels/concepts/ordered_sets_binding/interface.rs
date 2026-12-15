//! Temporarily borrow the executing frame for set operations.
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Set operations see the current execution until they return their output.
pub(crate) trait OrderedSetsBindingServicePort<'scope, 'frame, S: Tables> {
    /// Borrow a set kernel without moving or rebuilding the active frame.
    fn ordered_sets(&mut self) -> impl OrderedSetsServicePort<'scope, 'frame, S>;
}
