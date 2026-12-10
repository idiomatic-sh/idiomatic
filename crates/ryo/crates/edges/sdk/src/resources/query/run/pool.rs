//! `WorkerPool` construction, host-parallelism capping, eager Rayon validation, and kit-forwarding
//! scheduler adapters (`DefaultScheduler`, `SequentialScheduler`, `PoolScheduler`).

use super::connections::{DefaultScheduler, SequentialScheduler, host_parallelism};
use super::types::WorkerPool;
use crate::domain::capacity::types::{SharedScheduler, Workers};
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_query::outbound::scheduler::types::{JobCount, JobNumber, Spread, WorkersAsked};
use ryo_query::{SchedulerError, SchedulerPort, WorkerCount};
use std::sync::Arc;

impl<I: Instruments> SchedulerPort for DefaultScheduler<I> {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        ryo_query::outbound::scheduler::factory::rayon_over(
            self.connection.clone(),
            self.kit.clone(),
        )
        .spread(jobs, work)
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        ryo_query::outbound::scheduler::factory::rayon_over(
            self.connection.clone(),
            self.kit.clone(),
        )
        .on_owner(work)
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        ryo_query::outbound::scheduler::factory::rayon_over(
            self.connection.clone(),
            self.kit.clone(),
        )
        .spread_workers(limit, work)
    }
}

impl<I: Instruments> SchedulerPort for SequentialScheduler<I> {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        ryo_query::outbound::scheduler::factory::sequential(self.kit.clone()).spread(jobs, work)
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        ryo_query::outbound::scheduler::factory::sequential(self.kit.clone()).on_owner(work)
    }

    fn spread_workers<T, F>(&self, limit: JobCount, work: F) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, JobCount) -> T + Sync,
    {
        ryo_query::outbound::scheduler::factory::sequential(self.kit.clone())
            .spread_workers(limit, work)
    }
}

/// Clamps `asked` to the host's logical CPU count so oversized requests never spawn excessive OS
/// threads.
#[must_use = "size worker pool from clamped count"]
pub(super) fn clamp_to_host(asked: Workers, host: u32) -> u32 {
    let cap = host.max(1_u32);
    let requested = u32::try_from(asked.0.get()).unwrap_or(cap);
    requested.min(cap).max(1_u32)
}

impl From<Workers> for WorkerPool {
    fn from(workers: Workers) -> Self {
        build_workers_pool(workers, host_parallelism())
    }
}

impl WorkerPool {
    /// Builds a host-clamped Rayon worker pool with silent default instrumentation, eagerly
    /// validating pool construction so initialization failures surface immediately.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] if the underlying Rayon pool cannot be created or initialized.
    pub fn try_from_workers(workers: Workers) -> Result<Self, SchedulerError> {
        try_build_workers_pool(workers, host_parallelism(), InstrumentsOff, true)
    }

    /// Wraps a caller-supplied [`SchedulerPort`] and worker count without building a new pool.
    #[must_use = "pass the WorkerPool into Linter::new, Linter::instrumented, or query::run"]
    pub fn over<S>(scheduler: S, workers: WorkerCount) -> WorkerPool<S>
    where
        S: SchedulerPort + 'static,
    {
        Self::over_shared(Arc::new(scheduler), workers)
    }

    /// Wraps a caller-owned `Arc<S>` [`SchedulerPort`] handle and worker count without extra
    /// indirection.
    #[must_use = "pass the WorkerPool into Linter::new, Linter::instrumented, or query::run"]
    pub const fn over_shared<S>(scheduler: Arc<S>, workers: WorkerCount) -> WorkerPool<S>
    where
        S: SchedulerPort + 'static,
    {
        WorkerPool {
            scheduler,
            workers,
            rebindable_connection: None,
        }
    }

    /// Builds a Rayon worker pool sized to the host's available parallelism, eagerly validating
    /// pool creation and instrumenting every dispatch with `kit`.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] if the underlying Rayon pool cannot be created or initialized.
    pub fn try_default<I>(kit: I) -> Result<WorkerPool<DefaultScheduler<I>>, SchedulerError>
    where
        I: Instruments,
    {
        let host = host_parallelism();
        let scheduler = DefaultScheduler::for_workers(WorkersAsked::from(host), kit);
        scheduler.on_owner(|| ())?;
        Ok(WorkerPool {
            scheduler: Arc::new(scheduler),
            workers: WorkerCount::from(host),
            rebindable_connection: None,
        })
    }

    /// Builds a Rayon worker pool clamped to host parallelism, eagerly validating pool creation
    /// and instrumenting every dispatch with `kit`.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] if the underlying Rayon pool cannot be created or initialized.
    pub fn with_workers<I>(
        workers: Workers,
        kit: I,
    ) -> Result<WorkerPool<DefaultScheduler<I>>, SchedulerError>
    where
        I: Instruments,
    {
        try_build_workers_pool(workers, host_parallelism(), kit, false)
    }

    /// Builds a single-worker pool that runs every job inline on the calling thread while
    /// instrumenting every dispatch with `kit`.
    #[must_use = "pass the WorkerPool into Linter::new, Linter::instrumented, or query::run"]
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

/// Builds a host-clamped [`WorkerPool`] for `From<Workers>`, marking its connection rebindable so
/// `Linter::instrumented` can attach the session's measurement kit.
fn build_workers_pool(workers: Workers, host: u32) -> WorkerPool {
    let clamped = clamp_to_host(workers, host);
    let scheduler = DefaultScheduler::for_workers(WorkersAsked::from(clamped), InstrumentsOff);
    let rebindable = scheduler.connection.clone();
    WorkerPool {
        scheduler: Arc::new(scheduler),
        workers: WorkerCount::from(clamped),
        rebindable_connection: Some(rebindable),
    }
}

/// Builds and eagerly validates a host-clamped [`WorkerPool`] instrumented with `kit`.
fn try_build_workers_pool<I>(
    workers: Workers,
    host: u32,
    kit: I,
    rebindable: bool,
) -> Result<WorkerPool<DefaultScheduler<I>>, SchedulerError>
where
    I: Instruments,
{
    let clamped = clamp_to_host(workers, host);
    let scheduler = DefaultScheduler::for_workers(WorkersAsked::from(clamped), kit);
    scheduler.on_owner(|| ())?;
    let rebindable_connection = rebindable.then(|| scheduler.connection.clone());
    Ok(WorkerPool {
        scheduler: Arc::new(scheduler),
        workers: WorkerCount::from(clamped),
        rebindable_connection,
    })
}

/// Internal scheduler handle that automatically re-binds a `From<Workers>` Rayon connection to the
/// active session kit `K` so instrumentation points are never dropped in `Linter::instrumented`.
#[derive(Debug)]
pub(super) enum PoolScheduler<S, K: Instruments> {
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
    pub(super) fn from_owned_pool(pool: WorkerPool<S>, kit: K) -> Self {
        match pool.rebindable_connection {
            Some(connection) => Self::Rebound(DefaultScheduler::with_connection(connection, kit)),
            None => Self::Direct {
                scheduler: SharedScheduler::from_arc(pool.scheduler),
                workers: pool.workers,
            },
        }
    }

    /// Selects either a kit-rebound Rayon handle (when `pool` was built via uninstrumented
    /// `From<Workers>`) or the pool's direct scheduler by borrowing `pool`.
    #[must_use = "pass PoolScheduler into composition"]
    pub(super) fn from_pool(pool: &WorkerPool<S>, kit: K) -> Self {
        match &pool.rebindable_connection {
            Some(connection) => {
                Self::Rebound(DefaultScheduler::with_connection(connection.clone(), kit))
            }
            None => Self::Direct {
                scheduler: SharedScheduler::from_arc(Arc::clone(&pool.scheduler)),
                workers: pool.workers,
            },
        }
    }
}

impl<S: SchedulerPort, K: Instruments> SchedulerPort for PoolScheduler<S, K> {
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
