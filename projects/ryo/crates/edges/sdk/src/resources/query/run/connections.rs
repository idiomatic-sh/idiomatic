//! The connections of `query run`: opens host parallelism, canonical root paths, and Rayon
//! thread-pool handles once for the edge.

use super::pool::PoolScheduler;
use crate::domain::cache::types::normalize_path_with;
use crate::domain::capacity::types::Workers;
use core::fmt;
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::RootPath;
use ryo_query::outbound::scheduler::factory::SharedPoolConnection;
use ryo_query::outbound::scheduler::types::WorkersAsked;
use ryo_query::{SchedulerError, SchedulerPort, WorkerCount};
use ryo_store::column_pool::interface::ColumnPool;
use ryo_store::tables::concepts::answer_rows::service::AnswerService;
use ryo_store::tables::concepts::distinct::service::DistinctService;
use ryo_store::tables::concepts::kept_indexes::service::IndexService;
use ryo_store::tables::concepts::packed_table::service::ReceiveService;
use ryo_store::tables::concepts::packed_words::service::WordEncoder;
use ryo_store::tables::concepts::population::service::PopulationService;
use ryo_store::tables::concepts::prepared_shape::service::ShapeService;
use ryo_store::tables::concepts::store::service::PackService;
use ryo_store::tables::concepts::store::types::StoreParts;
use ryo_store::tables::concepts::stores::interface::WorkerBuilder;
use ryo_store::tables::concepts::stores::types::WorkerLease;
use ryo_store::tables::concepts::worker_column::service::ColumnService;
use ryo_store::tables::concepts::worker_room::service::RoomService;
use ryo_store::tables::concepts::worker_room::types::WorkerRoom;
use ryo_store::tables::concepts::worker_table::service::TableService;
use ryo_store::tables::concepts::worker_writer::service::WriterService;
use ryo_store::tables::service::StoreService;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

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
    pub(super) const fn host_workers(self) -> WorkersAsked {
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
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

/// Worker pool and concurrency count chosen by the caller for query execution.
///
/// The SDK never creates a global pool; callers construct a pool once via [`From<Workers>`],
/// [`WorkerPool::default_with`], [`WorkerPool::with_workers`], [`WorkerPool::current_thread`], or
/// [`WorkerPool::over`], and may call [`WorkerPool::verify`] to eagerly validate thread-pool
/// creation.
pub struct WorkerPool<S = DefaultScheduler> {
    /// Shareable handle to the underlying scheduler.
    scheduler: Arc<S>,
    /// Worker concurrency count advertised to closed cross-file spreads.
    workers: WorkerCount,
    /// Owned Rayon pool connection retained for re-binding into `Linter::instrumented` or
    /// `Runner::instrumented` when constructed via the uninstrumented `From<Workers>` path.
    rebindable_connection: Option<PoolHandle>,
}

impl<S> WorkerPool<S> {
    /// Reuse the caller's scheduler or bind the original uninstrumented pool to the session kit.
    pub(super) fn bind<I>(self, kit: I) -> PoolScheduler<S, DefaultScheduler<I>>
    where
        I: Instruments,
    {
        match self.rebindable_connection {
            Some(connection) => {
                PoolScheduler::Rebound(DefaultScheduler::with_connection(connection, kit))
            }
            None => PoolScheduler::Direct {
                scheduler: self.scheduler,
                workers: self.workers,
            },
        }
    }

    /// Returns the resolved worker concurrency count of this pool.
    #[must_use = "inspect the pool's effective worker count"]
    pub const fn workers(&self) -> WorkerCount {
        self.workers
    }
}

impl<S> Clone for WorkerPool<S> {
    fn clone(&self) -> Self {
        Self {
            scheduler: Arc::clone(&self.scheduler),
            workers: self.workers,
            rebindable_connection: self.rebindable_connection.clone(),
        }
    }
}

impl<S> fmt::Debug for WorkerPool<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(WorkerPool))
            .field(stringify!(workers), &self.workers)
            .finish_non_exhaustive()
    }
}

/// Clamps `asked` to the host's logical CPU count so oversized requests never spawn excessive OS
/// threads.
#[must_use = "size worker pool from clamped count"]
fn clamp_to_host(asked: Workers, host: WorkersAsked) -> WorkerCount {
    let cap = u32::from(host).max(1_u32);
    let requested = u32::try_from(asked.0.get()).unwrap_or(cap);
    WorkerCount::from(requested.min(cap).max(1_u32))
}

impl From<Workers> for WorkerPool {
    fn from(workers: Workers) -> Self {
        let clamped = clamp_to_host(workers, host_parallelism());
        let scheduler = DefaultScheduler::uninstrumented(WorkersAsked::from(u32::from(clamped)));
        let rebindable = scheduler.connection.clone();
        Self {
            scheduler: Arc::new(scheduler),
            workers: clamped,
            rebindable_connection: Some(rebindable),
        }
    }
}

impl<S: SchedulerPort> WorkerPool<S> {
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
    /// Wraps a caller-supplied [`SchedulerPort`] and worker count without building a new pool.
    /// Clone the returned [`WorkerPool`] to share one scheduler across multiple `Linter` or
    /// `Runner` instances.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn over<S>(scheduler: S, workers: WorkerCount) -> WorkerPool<S>
    where
        S: SchedulerPort + 'static,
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
        let host = host_parallelism();
        let scheduler = DefaultScheduler::for_workers(host, kit);
        Self::over(scheduler, WorkerCount::from(u32::from(host)))
    }

    /// Builds a Rayon worker pool clamped to host parallelism and instrumenting every dispatch
    /// with `kit`.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn with_workers<I>(workers: Workers, kit: I) -> WorkerPool<DefaultScheduler<I>>
    where
        I: Instruments,
    {
        let clamped = clamp_to_host(workers, host_parallelism());
        let scheduler = DefaultScheduler::for_workers(WorkersAsked::from(u32::from(clamped)), kit);
        Self::over(scheduler, clamped)
    }

    /// Builds a single-worker pool that runs every job inline on the calling thread while
    /// instrumenting every dispatch with `kit`.
    #[must_use = "pass the WorkerPool into Linter or Runner"]
    pub fn current_thread<I>(kit: I) -> WorkerPool<SequentialScheduler<I>>
    where
        I: Instruments,
    {
        Self::over(SequentialScheduler::new(kit), WorkerCount::from(1_u32))
    }
}

/// Population implementation used by this adapter.
type Pieces<I> = PopulationService<I, RoomService<I>, IndexService<I>>;
/// Shared services of one worker.
type Worker<P, I> =
    TableService<P, I, RoomService<I>, IndexService<I>, ColumnService<I>, Pieces<I>>;
/// A worker store bound to the selected column pool and recorder.
type Store<P, I> = StoreService<
    Worker<P, I>,
    I,
    DistinctService<Worker<P, I>, I>,
    WriterService<Worker<P, I>, I>,
    PackService<I, RoomService<I>, Pieces<I>>,
    ShapeService<I>,
    AnswerService<I>,
    ReceiveService<I>,
>;

/// Bind one worker's services with the recorder chosen by the run.
#[derive(Clone, Debug)]
pub(crate) struct TableWorker<I> {
    /// Shared instrumentation for worker-local services.
    pub(super) kit: I,
}
impl<P: ColumnPool, I: Instruments> WorkerBuilder<P> for TableWorker<I> {
    type Store = Store<P, I>;
    fn build(&self, worker: WorkerLease<P>) -> Self::Store {
        let instruments = self.kit.clone();
        StoreService::new(worker, instruments.clone(), |pool| {
            let room = Rc::new(WorkerRoom::default());
            let rooms = Rc::new(RoomService::new(Rc::clone(&room), instruments.clone()));
            let indexes = Rc::new(IndexService::new(Rc::clone(&room), instruments.clone()));
            let population = Rc::new(PopulationService::new(
                Rc::clone(&rooms),
                Rc::clone(&indexes),
                instruments.clone(),
            ));
            let context = Rc::new(TableService::new(
                pool,
                instruments.clone(),
                Rc::clone(&rooms),
                indexes,
                ColumnService::new(instruments.clone()),
                Rc::clone(&population),
            ));
            StoreParts {
                distinct: DistinctService::new(
                    Rc::clone(&context),
                    ryo_table::row_key::service::RowGrouping::new(instruments.clone()),
                    instruments.clone(),
                ),
                writers: WriterService::new(Rc::clone(&context), instruments.clone()),
                packs: PackService::new(
                    rooms,
                    population,
                    ryo_table::table::service::WordTranslator::new(instruments.clone()),
                    WordEncoder::new(instruments.clone()),
                    instruments.clone(),
                ),
                shapes: ShapeService::new(instruments.clone()),
                answers: AnswerService::new(instruments.clone()),
                receiver: ReceiveService::new(room, instruments.clone()),
                context,
            }
        })
    }
}
