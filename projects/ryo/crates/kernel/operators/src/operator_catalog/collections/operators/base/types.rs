//! Borrow the selected observer and the active output frame together.
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Publish a base table using the active worker's store.
pub(crate) struct BaseWriter<'a, I, S: WorkerTablesServicePort>(
    /// Observer selected by the output policy.
    pub(super) &'a I,
    /// Frame that owns temporary and published tables.
    pub(super) &'a mut FileBuffers<S>,
);
