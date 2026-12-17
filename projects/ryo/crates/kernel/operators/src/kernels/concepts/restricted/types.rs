//! Exclusive frame loan and its ready inputs for one bounded probe.
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// All loans end together before another probe can reuse the worker's frame.
pub(super) struct RestrictedSession<'work, 'input: 'work, O, S: Tables + 'input> {
    /// Paired operations, outputs and writers selected by the worker.
    pub(super) owner: &'work O,
    /// Temporary tables and retained allocation state.
    pub(super) buffers: &'work mut FileBuffers<S>,
    /// Ready readers lent only for this probe.
    pub(super) inputs: &'work [S::Reader<'input>],
}
