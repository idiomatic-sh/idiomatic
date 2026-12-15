//! What the `scheduler` outbound port promises to the query workflow.

use super::errors::SchedulerError;
use super::types::{JobCount, JobNumber, Spread};

/// Dispatches numbered job batches across configured workers and executes callbacks on the
/// pool's owner thread.
pub trait SchedulerOutboundPort: Send + Sync {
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

    /// Runs `work` once per active worker slot (capped at `limit`), passing each worker's
    /// zero-based [`JobNumber`] and the active worker count as [`JobCount`].
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError::Unavailable`] if the underlying pool failed to initialize, or
    /// [`SchedulerError::NoWorkers`] if no worker slot could execute the batch.
    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync;
}
