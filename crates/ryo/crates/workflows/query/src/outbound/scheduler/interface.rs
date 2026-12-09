//! What the `scheduler` outbound port promises to the query workflow.

use super::errors::SchedulerError;
use super::types::{JobNumber, Spread, WorkerCount};

/// Dispatches numbered job batches across configured workers and executes callbacks on the
/// pool's owner thread.
pub trait SchedulerPort: Send + Sync {
    /// Reports the effective worker count of this scheduler adapter.
    fn workers(&self) -> WorkerCount;

    /// Runs `work` once per element in `jobs` with its zero-based [`JobNumber`] and returns the
    /// results in deterministic job-index order.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError::Unavailable`] if the underlying pool failed to initialize, or
    /// [`SchedulerError::NoWorkers`] if no worker slot could execute the batch.
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync;

    /// Runs `work` on the scheduler's designated owner thread (worker zero for pooled adapters,
    /// or the invoking thread for sequential/in-memory adapters).
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError::Unavailable`] if the underlying pool failed to initialize, or
    /// [`SchedulerError::NoWorkers`] if the owner worker could not execute the callback.
    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send;
}
