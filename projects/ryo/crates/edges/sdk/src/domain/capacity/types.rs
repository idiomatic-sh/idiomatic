//! Shared worker-count and scheduler-sharing types for SDK compositions.

use core::num::NonZeroUsize;
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread};
use ryo_query::{SchedulerError, SchedulerOutboundPort};
use std::sync::Arc;

/// Positive number of worker threads requested when constructing a worker pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Workers(pub NonZeroUsize);

/// Shared handle forwarding [`SchedulerOutboundPort`] calls to one underlying scheduler instance.
#[derive(Debug)]
pub(crate) struct SharedScheduler<S>(Arc<S>);

impl<S> SharedScheduler<S> {
    /// Wraps an existing shared scheduler handle.
    #[must_use = "pass the shared scheduler into SDK composition"]
    pub(crate) const fn from_arc(scheduler: Arc<S>) -> Self {
        Self(scheduler)
    }
}

impl<S> Clone for SharedScheduler<S> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<S: SchedulerOutboundPort> SchedulerOutboundPort for SharedScheduler<S> {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        self.0.spread(jobs, work)
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        self.0.on_owner(work)
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        self.0.spread_workers(limit, work)
    }
}

/// Cross-file spread scheduler selecting either the caller's pool or a single-worker runner when
/// the chosen cache limits closed spreads to one worker.
#[derive(Clone, Debug)]
pub(crate) enum ClosedSpreadScheduler<P, S> {
    /// Spread across the caller's worker pool.
    Pooled(P),
    /// Limit closed spread to one worker inline.
    Single(S),
}

impl<P: SchedulerOutboundPort, S: SchedulerOutboundPort> SchedulerOutboundPort
    for ClosedSpreadScheduler<P, S>
{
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
