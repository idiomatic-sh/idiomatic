//! Dispatch over a caller-supplied scheduler or a pool rebound by the connection root.

use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_query::{SchedulerError, SchedulerPort, WorkerCount};
use std::sync::Arc;

/// The selected scheduler and closed-spread policy for this session.
#[derive(Debug)]
pub(super) enum PoolScheduler<S, R> {
    /// Caller-supplied or already-instrumented scheduler paired with its pool worker count.
    Direct {
        /// Shared underlying scheduler.
        scheduler: Arc<S>,
        /// Effective worker concurrency configured on the `WorkerPool`.
        workers: WorkerCount,
    },
    /// Owned scheduler bound to the session kit.
    Rebound(R),
}

impl<S, R: Clone> Clone for PoolScheduler<S, R> {
    fn clone(&self) -> Self {
        match self {
            Self::Direct { scheduler, workers } => Self::Direct {
                scheduler: Arc::clone(scheduler),
                workers: *workers,
            },
            Self::Rebound(rebound) => Self::Rebound(rebound.clone()),
        }
    }
}

impl<S: SchedulerPort, R: SchedulerPort> SchedulerPort for PoolScheduler<S, R> {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        match self {
            Self::Direct { scheduler, .. } => scheduler.spread(jobs, work),
            Self::Rebound(rebound) => rebound.spread(jobs, work),
        }
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        match self {
            Self::Direct { scheduler, .. } => scheduler.on_owner(work),
            Self::Rebound(rebound) => rebound.on_owner(work),
        }
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        match self {
            Self::Direct { scheduler, workers } => {
                let active = u32::from(*workers).max(1_u32).min(u32::from(limit));
                let share = JobCount::from(active);
                let slots = vec![share; usize::try_from(active).unwrap_or(0_usize)];
                scheduler.spread(slots, work)
            }
            Self::Rebound(rebound) => rebound.spread_workers(limit, work),
        }
    }
}
