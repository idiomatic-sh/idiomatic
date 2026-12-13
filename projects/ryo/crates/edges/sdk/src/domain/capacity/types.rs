//! Shared worker-count and scheduler-sharing types for SDK compositions.

use core::num::NonZeroUsize;
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_query::{SchedulerError, SchedulerPort};

/// Positive number of worker threads requested when constructing a worker pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Workers(pub NonZeroUsize);

/// Cross-file spread scheduler selecting either the caller's pool or a single-worker runner when
/// the chosen cache limits closed spreads to one worker.
#[derive(Clone, Debug)]
pub(crate) enum ClosedSpreadScheduler<P, S> {
    /// Spread across the caller's worker pool.
    Pooled(P),
    /// Limit closed spread to one worker inline.
    Single(S),
}

impl<P: SchedulerPort, S: SchedulerPort> SchedulerPort for ClosedSpreadScheduler<P, S> {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        match self {
            Self::Pooled(pool) => pool.spread(jobs, work),
            Self::Single(single) => single.spread(jobs, work),
        }
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        match self {
            Self::Pooled(pool) => pool.on_owner(work),
            Self::Single(single) => single.on_owner(work),
        }
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        match self {
            Self::Pooled(pool) => pool.spread_workers(limit, work),
            Self::Single(single) => single.spread_workers(limit, work),
        }
    }
}
