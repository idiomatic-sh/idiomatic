//! The connections of `query run`: opens host parallelism, canonical root paths, and Rayon
//! thread-pool handles once for the edge.

use crate::domain::cache::types::normalize_path_with;
use instrumentation::Instruments;
use ryo_language::RootPath;
use ryo_query::SchedulerError;
use ryo_query::SchedulerOutboundPort;
use ryo_query::outbound::scheduler::factory::SharedPoolConnection;
use ryo_query::outbound::scheduler::types::JobCount;
use ryo_query::outbound::scheduler::types::JobNumber;
use ryo_query::outbound::scheduler::types::Spread;
use ryo_query::outbound::scheduler::types::WorkersAsked;
use std::path::Path;

/// Select silent instrumentation for SDK connections and language providers.
pub use instrumentation::Off as InstrumentsOff;

/// Opaque shareable handle to a constructed Rayon thread-pool connection.
#[derive(Clone, Debug)]
pub(super) struct PoolHandle(SharedPoolConnection);

impl PoolHandle {
    /// Opens a shareable Rayon pool handle sized to `workers`.
    #[must_use = "store PoolHandle inside DefaultScheduler"]
    pub(super) fn open(workers: WorkersAsked) -> Self {
        Self(SharedPoolConnection::new(workers))
    }

    /// Returns a clone of the underlying connection handle for composition.
    #[must_use = "pass the cloned handle into ryo_query::outbound::scheduler::factory::rayon_over"]
    pub(super) fn inner(&self) -> SharedPoolConnection {
        self.0.clone()
    }
}

/// Reads the host logical CPU count, falling back to `1` if unavailable.
#[must_use = "cap worker pool sizes to host parallelism"]
pub(crate) fn host_parallelism() -> WorkersAsked {
    let available =
        std::thread::available_parallelism().map_or(1_usize, core::num::NonZeroUsize::get);
    let clamped = u32::try_from(available).unwrap_or(u32::MAX).max(1_u32);
    WorkersAsked::from(clamped)
}

/// Canonicalizes a disk request's root path into a stable UTF-8 key so `/r`, `/r/`, `./r`, and
/// symlinked aliases resolve to the same root entry without false splits.
pub(super) fn canonical_root_key(path: &Path) -> Option<RootPath> {
    // Reject non-UTF-8 raw paths up front so `PipelineService` surfaces `PathNotText`.
    let _raw_utf8 = path.to_str()?;
    let cwd_buf;
    let base = if path.is_absolute() {
        None
    } else {
        let Ok(dir) = std::env::current_dir() else {
            return None;
        };
        cwd_buf = dir;
        Some(cwd_buf.as_path())
    };
    let normalized = normalize_path_with(base, path, |candidate| std::fs::canonicalize(candidate))?;
    normalized
        .to_str()
        .map(|text| RootPath::from(text.to_owned()))
}

/// Opened connections for `query run`, capturing host parallelism once at the edge boundary.
#[derive(Clone, Copy, Debug)]
pub(crate) struct QueryRunConnections {
    /// Host logical CPU count observed when opening `query run` connections.
    host_workers: WorkersAsked,
}

impl QueryRunConnections {
    /// Returns the observed host logical CPU count.
    #[must_use = "cap closed cross-file worker count to host parallelism"]
    pub(crate) const fn host_workers(self) -> WorkersAsked {
        self.host_workers
    }
}

/// Opens the default connections for `query run`.
#[must_use = "pass QueryRunConnections into composition"]
pub(crate) fn connect() -> QueryRunConnections {
    QueryRunConnections {
        host_workers: host_parallelism(),
    }
}

/// Default Rayon-backed scheduler created by `WorkerPool::default_with`,
/// `WorkerPool::with_workers`, or `From<Workers>`.
#[derive(Clone, Debug)]
pub struct DefaultScheduler<I: Instruments = InstrumentsOff> {
    /// Owned shareable handle to the constructed Rayon pool.
    pub(super) connection: PoolHandle,
    /// Measuring kit forwarded to `ryo_query`'s Rayon scheduler adapter on every dispatch.
    pub(super) kit: I,
}

impl DefaultScheduler<InstrumentsOff> {
    /// Constructs a shareable Rayon pool sized to `workers` with silent instrumentation.
    #[must_use = "wrap DefaultScheduler in WorkerPool"]
    pub(super) fn uninstrumented(workers: WorkersAsked) -> Self {
        Self::for_workers(workers, InstrumentsOff)
    }
}

impl<I: Instruments> DefaultScheduler<I> {
    /// Constructs a shareable Rayon pool sized to `workers` and instrumented with `kit`.
    #[must_use = "wrap DefaultScheduler in WorkerPool"]
    pub(super) fn for_workers(workers: WorkersAsked, kit: I) -> Self {
        Self {
            connection: PoolHandle::open(workers),
            kit,
        }
    }

    /// Re-wraps an existing [`PoolHandle`] with a new measurement kit `kit`.
    #[must_use = "use the rebound DefaultScheduler for instrumented Linter or Runner dispatch"]
    pub(super) const fn with_connection(connection: PoolHandle, kit: I) -> Self {
        Self { connection, kit }
    }
}

/// Single-threaded inline scheduler created by `WorkerPool::current_thread`.
#[derive(Clone, Debug)]
pub struct SequentialScheduler<I: Instruments = InstrumentsOff> {
    /// Measuring kit forwarded to `ryo_query`'s sequential scheduler adapter on every dispatch.
    pub(super) kit: I,
}

impl<I: Instruments> SequentialScheduler<I> {
    /// Constructs a sequential inline scheduler instrumented with `kit`.
    #[must_use = "wrap SequentialScheduler in WorkerPool"]
    pub(crate) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> SchedulerOutboundPort for DefaultScheduler<I> {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        ryo_query::outbound::scheduler::factory::rayon_over(
            self.connection.inner(),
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
            self.connection.inner(),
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
            self.connection.inner(),
            self.kit.clone(),
        )
        .spread_workers(limit, work)
    }
}

impl<I: Instruments> SchedulerOutboundPort for SequentialScheduler<I> {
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
