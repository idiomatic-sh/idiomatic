//! What the `scheduler` outbound port promises to the query workflow.

use super::errors::SchedulerError;
use super::types::{JobCount, JobNumber, ScheduledJobs, Spread};

/// Dispatches numbered job batches across configured workers and executes callbacks on the
/// pool's owner thread.
pub(crate) trait SchedulerOutboundPort: Send + Sync {
    /// Bound session running `F` once per numbered job in deterministic index order.
    type SpreadSession<'a, J, T, F>: From<(&'a Self, F)> + SpreadRunServicePort<J, T>
    where
        Self: 'a,
        J: Send + 'a,
        T: Send + 'a,
        F: Fn(JobNumber, J) -> T + Sync + 'a;

    /// Bound session running `F` once on the scheduler's designated owner thread.
    type OwnerSession<'a, T, F>: From<(&'a Self, F)> + OwnerRunServicePort<T>
    where
        Self: 'a,
        T: Send + 'a,
        F: FnOnce() -> T + Send + 'a;

    /// Bound session running `F` once per active worker slot up to a caller-supplied limit.
    type WorkersSession<'a, T, F>: From<(&'a Self, F)> + WorkersRunServicePort<T>
    where
        Self: 'a,
        T: Send + 'a,
        F: Fn(JobNumber, JobCount) -> T + Sync + 'a;

    /// Reports the maximum concurrent job slots available on this scheduler.
    fn slots(&self) -> JobCount;
}

/// Borrowed dispatch handle running numbered jobs in deterministic order.
pub(crate) trait SpreadRunServicePort<J, T> {
    /// Runs the bound job closure once per element in `jobs` with its zero-based [`JobNumber`]
    /// and returns results in deterministic job-index order.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError::Unavailable`] if the underlying pool failed to initialize, or
    /// [`SchedulerError::NoWorkers`] if no worker slot could execute the batch.
    fn spread(self, jobs: ScheduledJobs<J>) -> Result<Spread<T>, SchedulerError>;
}

/// Borrowed dispatch handle running one callback on the scheduler's designated owner thread.
pub(crate) trait OwnerRunServicePort<T> {
    /// Runs the bound callback on worker zero for pooled adapters, or on the invoking thread
    /// for sequential/in-memory adapters.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError::Unavailable`] if the underlying pool failed to initialize, or
    /// [`SchedulerError::NoWorkers`] if the owner worker could not execute the callback.
    fn on_owner(self) -> Result<T, SchedulerError>;
}

/// Borrowed dispatch handle invoking one callback per active worker slot.
pub(crate) trait WorkersRunServicePort<T> {
    /// Runs the bound callback once per active worker slot (capped at `limit`), passing each
    /// worker's zero-based [`JobNumber`] and the active worker count as [`JobCount`].
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError::Unavailable`] if the underlying pool failed to initialize, or
    /// [`SchedulerError::NoWorkers`] if no worker slot could execute the batch.
    fn spread_workers(self, limit: JobCount) -> Result<Spread<T>, SchedulerError>;
}
