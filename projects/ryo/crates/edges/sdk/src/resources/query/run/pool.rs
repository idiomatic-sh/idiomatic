//! `WorkerPool` construction, host-parallelism capping, eager Rayon verification, and
//! kit-rebinding `PoolScheduler`.
use super::connections;
use super::connections::{DefaultScheduler, SequentialScheduler};
use super::types::WorkerPool;
use crate::domain::capacity::types::{SharedScheduler, Workers};
use instrumentation::Instruments;
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread, WorkersAsked};
use ryo_query::{SchedulerError, SchedulerOutboundPort, WorkerCount};
use std::sync::Arc;

/// Clamps `asked` to the host's logical CPU count so oversized requests never spawn excessive OS
/// threads.
#[must_use = "size worker pool from clamped count"]
pub(super) fn clamp_to_host(asked: Workers, host: WorkersAsked) -> WorkerCount {
    let cap = u32::from(host).max(1_u32);
    let requested = u32::try_from(asked.0.get()).unwrap_or(cap);
    WorkerCount::from(requested.min(cap).max(1_u32))
}

impl From<Workers> for WorkerPool {
    fn from(workers: Workers) -> Self {
        let clamped = clamp_to_host(workers, connections::host_parallelism());
        let scheduler = DefaultScheduler::uninstrumented(WorkersAsked::from(u32::from(clamped)));
        let rebindable = scheduler.connection.clone();
        Self {
            scheduler: Arc::new(scheduler),
            workers: clamped,
            rebindable_connection: Some(rebindable),
        }
    }
}

impl<S: SchedulerOutboundPort> WorkerPool<S> {
    /// Eagerly validates that the underlying thread pool can spawn and run a task on its owner
    /// thread.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] if the underlying Rayon pool cannot be created or initialized.
    pub fn verify(&self) -> Result<(), SchedulerError> {
        self.scheduler.on_owner(|| ())
    }
}

impl WorkerPool {
    /// Wraps a caller-supplied [`SchedulerOutboundPort`] and worker count without building a new pool.
    /// Clone the returned [`WorkerPool`] to share one scheduler across multiple `Linter` or
    /// `Runner` instances.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn over<S>(scheduler: S, workers: WorkerCount) -> WorkerPool<S>
    where
        S: SchedulerOutboundPort + 'static,
    {
        WorkerPool {
            scheduler: Arc::new(scheduler),
            workers,
            rebindable_connection: None,
        }
    }

    /// Builds a Rayon worker pool sized to the host's available parallelism and instrumenting
    /// every dispatch with `kit`.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn default_with<I>(kit: I) -> WorkerPool<DefaultScheduler<I>>
    where
        I: Instruments,
    {
        let host = connections::host_parallelism();
        let scheduler = DefaultScheduler::for_workers(host, kit);
        WorkerPool {
            scheduler: Arc::new(scheduler),
            workers: WorkerCount::from(u32::from(host)),
            rebindable_connection: None,
        }
    }

    /// Builds a Rayon worker pool clamped to host parallelism and instrumenting every dispatch
    /// with `kit`.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn with_workers<I>(workers: Workers, kit: I) -> WorkerPool<DefaultScheduler<I>>
    where
        I: Instruments,
    {
        let clamped = clamp_to_host(workers, connections::host_parallelism());
        let scheduler = DefaultScheduler::for_workers(WorkersAsked::from(u32::from(clamped)), kit);
        WorkerPool {
            scheduler: Arc::new(scheduler),
            workers: clamped,
            rebindable_connection: None,
        }
    }

    /// Builds a single-worker pool that runs every job inline on the calling thread while
    /// instrumenting every dispatch with `kit`.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn current_thread<I>(kit: I) -> WorkerPool<SequentialScheduler<I>>
    where
        I: Instruments,
    {
        WorkerPool {
            scheduler: Arc::new(SequentialScheduler::new(kit)),
            workers: WorkerCount::from(1_u32),
            rebindable_connection: None,
        }
    }
}

/// Internal scheduler handle that automatically re-binds a `From<Workers>` Rayon connection to the
/// active session kit `K` so instrumentation points are never dropped in `Linter::instrumented` or
/// `Runner::instrumented`.
#[derive(Debug)]
pub(crate) enum PoolScheduler<S, K: Instruments> {
    /// Caller-supplied or already-instrumented scheduler paired with its pool worker count.
    Direct {
        /// Shared underlying scheduler.
        scheduler: SharedScheduler<S>,
        /// Effective worker concurrency configured on the `WorkerPool`.
        workers: WorkerCount,
    },
    /// Owned Rayon pool re-bound to the active session kit `K`.
    Rebound(DefaultScheduler<K>),
}

impl<S, K: Instruments> Clone for PoolScheduler<S, K> {
    fn clone(&self) -> Self {
        match self {
            Self::Direct { scheduler, workers } => Self::Direct {
                scheduler: scheduler.clone(),
                workers: *workers,
            },
            Self::Rebound(rebound) => Self::Rebound(rebound.clone()),
        }
    }
}

impl<S, K: Instruments> PoolScheduler<S, K> {
    /// Selects either a kit-rebound Rayon handle (when `pool` was built via uninstrumented
    /// `From<Workers>`) or the pool's direct scheduler by consuming `pool`.
    #[must_use = "pass PoolScheduler into composition"]
    pub(crate) fn from_owned_pool(pool: WorkerPool<S>, kit: K) -> Self {
        match pool.rebindable_connection {
            Some(connection) => Self::Rebound(DefaultScheduler::with_connection(connection, kit)),
            None => Self::Direct {
                scheduler: SharedScheduler::from_arc(pool.scheduler),
                workers: pool.workers,
            },
        }
    }
}

impl<S: SchedulerOutboundPort, K: Instruments> SchedulerOutboundPort for PoolScheduler<S, K> {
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
