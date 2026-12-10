//! The connections of `query run`: opens host parallelism and Rayon thread-pool handles once for
//! the edge.

use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_query::outbound::scheduler::factory::SharedPoolConnection;
use ryo_query::outbound::scheduler::types::WorkersAsked;

/// Reads the host logical CPU count, falling back to `1` if unavailable.
#[must_use = "cap worker pool sizes to host parallelism"]
pub(crate) fn host_parallelism() -> u32 {
    let available =
        std::thread::available_parallelism().map_or(1_usize, core::num::NonZeroUsize::get);
    u32::try_from(available).unwrap_or(u32::MAX).max(1_u32)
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
        host_workers: WorkersAsked::from(host_parallelism()),
    }
}

/// Default Rayon-backed scheduler created by `WorkerPool::try_default`, `WorkerPool::with_workers`,
/// `From<Workers>`, or `TryFrom<Workers>`.
#[derive(Clone, Debug)]
pub struct DefaultScheduler<I: Instruments = InstrumentsOff> {
    /// Owned shareable handle to the constructed Rayon pool.
    pub(super) connection: SharedPoolConnection,
    /// Measuring kit forwarded to `ryo_query`'s Rayon scheduler adapter on every dispatch.
    pub(super) kit: I,
}

impl<I: Instruments> DefaultScheduler<I> {
    /// Constructs a shareable Rayon pool sized to `workers` and instrumented with `kit`.
    #[must_use = "wrap DefaultScheduler in WorkerPool"]
    pub(super) fn for_workers(workers: WorkersAsked, kit: I) -> Self {
        Self {
            connection: SharedPoolConnection::new(workers),
            kit,
        }
    }

    /// Re-wraps an existing `SharedPoolConnection` with a new measurement kit `kit`.
    #[must_use = "use the rebound DefaultScheduler for instrumented Linter dispatch"]
    pub(super) const fn with_connection(connection: SharedPoolConnection, kit: I) -> Self {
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
