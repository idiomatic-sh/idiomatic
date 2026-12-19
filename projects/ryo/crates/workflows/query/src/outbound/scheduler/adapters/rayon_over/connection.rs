//! Owned Rayon thread-pool connection isolated inside `adapters/rayon_over`.

use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::types::{SchedulerFailure, WorkersAsked};
use rayon::{ThreadPool, ThreadPoolBuilder};

/// Owned Rayon thread-pool handle constructed once per `rayon_over` adapter instance.
#[derive(Debug)]
pub(super) struct OwnedPoolConnection(Result<ThreadPool, SchedulerError>);

impl OwnedPoolConnection {
    /// Builds an owned Rayon pool sized once from `workers` (`0` selects Rayon's default count).
    #[must_use = "pass the constructed OwnedPoolConnection into SchedulerRayonOverAdapter"]
    pub(super) fn new(workers: WorkersAsked) -> Self {
        let requested = usize::try_from(u32::from(workers)).unwrap_or(1_usize);
        let pool = ThreadPoolBuilder::new()
            .num_threads(requested)
            .build()
            .map_err(|error| SchedulerError::Unavailable {
                reason: SchedulerFailure::from(error.to_string()),
            });
        Self(pool)
    }

    /// Borrows the underlying Rayon thread pool, or returns any retained initialization error.
    pub(super) fn pool(&self) -> Result<&ThreadPool, SchedulerError> {
        match &self.0 {
            Ok(pool) => Ok(pool),
            Err(error) => Err(error.clone()),
        }
    }

    /// Builds a connection retaining a scripted pool error for unit testing.
    #[cfg(test)]
    pub(super) const fn refused(error: SchedulerError) -> Self {
        Self(Err(error))
    }
}
