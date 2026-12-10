//! Connection trait bridging caller-owned `rayon::ThreadPool` handles into
//! `scheduler::factory::rayon_over` without leaking `rayon` imports outside `adapters/rayon_over`.

use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::types::{SchedulerFailure, WorkersAsked};
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::sync::Arc;

/// Implemented automatically for every `P: AsRef<rayon::ThreadPool> + Send + Sync`.
pub trait PoolConnection: Send + Sync {
    /// Borrows the caller-supplied Rayon thread pool, or returns any retained build error.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError::Unavailable`] if the underlying pool failed to initialize.
    fn pool(&self) -> Result<&ThreadPool, SchedulerError>;
}

impl<P> PoolConnection for P
where
    P: AsRef<ThreadPool> + Send + Sync,
{
    fn pool(&self) -> Result<&ThreadPool, SchedulerError> {
        Ok(self.as_ref())
    }
}

/// Shareable handle to a Rayon worker pool constructed without exposing `rayon` or `Arc` at callers.
#[derive(Clone, Debug)]
pub struct SharedPoolConnection(Result<Arc<ThreadPool>, SchedulerError>);

impl SharedPoolConnection {
    /// Builds a shared Rayon thread pool sized once from `workers` (`0` selects Rayon's default
    /// thread count per [`WorkersAsked`]).
    #[must_use = "pass the constructed SharedPoolConnection into scheduler::factory::rayon_over"]
    pub fn new(workers: WorkersAsked) -> Self {
        let count = usize::try_from(u32::from(workers)).unwrap_or(1_usize);
        let pool = ThreadPoolBuilder::new()
            .num_threads(count)
            .build()
            .map(Arc::new)
            .map_err(|err| SchedulerError::Unavailable {
                reason: SchedulerFailure::from(err.to_string()),
            });
        Self(pool)
    }
}

impl PoolConnection for SharedPoolConnection {
    fn pool(&self) -> Result<&ThreadPool, SchedulerError> {
        match &self.0 {
            Ok(pool) => Ok(pool.as_ref()),
            Err(error) => Err(error.clone()),
        }
    }
}

/// Owned Rayon thread-pool connection used internally by [`crate::outbound::scheduler::factory::rayon`].
#[derive(Debug)]
pub(crate) struct OwnedPoolConnection(Result<ThreadPool, SchedulerError>);

impl OwnedPoolConnection {
    /// Builds an owned Rayon pool sized once from `workers` (`0` selects Rayon's default count).
    #[must_use = "pass the constructed OwnedPoolConnection into SchedulerRayonOverAdapter"]
    pub(crate) fn new(workers: WorkersAsked) -> Self {
        let requested = usize::try_from(u32::from(workers)).unwrap_or(1_usize);
        let pool = ThreadPoolBuilder::new()
            .num_threads(requested)
            .build()
            .map_err(|error| SchedulerError::Unavailable {
                reason: SchedulerFailure::from(error.to_string()),
            });
        Self(pool)
    }

    /// Builds a connection retaining a scripted pool error for unit testing.
    #[cfg(test)]
    pub(crate) const fn refused(error: SchedulerError) -> Self {
        Self(Err(error))
    }
}

impl PoolConnection for OwnedPoolConnection {
    fn pool(&self) -> Result<&ThreadPool, SchedulerError> {
        match &self.0 {
            Ok(pool) => Ok(pool),
            Err(error) => Err(error.clone()),
        }
    }
}
