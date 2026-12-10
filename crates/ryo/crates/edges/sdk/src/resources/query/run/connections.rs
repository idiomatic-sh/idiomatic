//! The connections of `query run`: opens Rayon thread-pool handles once for the edge.

use ryo_query::outbound::scheduler::factory::SharedPoolConnection;
use ryo_query::outbound::scheduler::types::WorkersAsked;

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
    let available =
        std::thread::available_parallelism().map_or(1_usize, core::num::NonZeroUsize::get);
    let raw = u32::try_from(available).unwrap_or(u32::MAX);
    QueryRunConnections {
        host_workers: WorkersAsked::from(raw),
    }
}

/// Default Rayon-backed scheduler created by `WorkerPool::from` from `Workers`.
#[derive(Clone, Debug)]
pub struct DefaultScheduler {
    /// Owned shareable handle to the constructed Rayon pool.
    pub(super) connection: SharedPoolConnection,
}

impl DefaultScheduler {
    /// Constructs a shareable Rayon pool sized to `workers`.
    #[must_use = "wrap DefaultScheduler in WorkerPool"]
    pub(super) fn for_workers(workers: WorkersAsked) -> Self {
        Self {
            connection: SharedPoolConnection::new(workers),
        }
    }
}
