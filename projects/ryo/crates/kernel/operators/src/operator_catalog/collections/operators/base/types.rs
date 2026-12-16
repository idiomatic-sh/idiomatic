//! Borrow the selected worker and its active output frame together.
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Publish a base table using the active worker's store.
pub(crate) struct BaseWriter<'a, Owner, S: WorkerTablesServicePort>(
    /// Worker providing the observer.
    pub(crate) &'a Owner,
    /// Frame that owns temporary and published tables.
    pub(crate) &'a mut FileBuffers<S>,
);
