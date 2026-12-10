//! The connections of `query run`: opens host parallelism, canonical root paths, and Rayon
//! thread-pool handles once for the edge.

use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_language::RootPath;
use ryo_query::outbound::scheduler::factory::SharedPoolConnection;
use ryo_query::outbound::scheduler::types::WorkersAsked;
use std::path::{Component, Path, PathBuf};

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

/// Resolves `path` to a canonical absolute path when it exists on disk, or canonicalizes its
/// deepest existing ancestor and appends remaining components lexically.
fn canonical_or_lexical(path: &Path) -> Option<PathBuf> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        let Ok(cwd) = std::env::current_dir() else {
            return None;
        };
        cwd.join(path)
    };
    if let Ok(canonical) = std::fs::canonicalize(&abs) {
        return Some(canonical);
    }
    let lexical = lexically_normalize(&abs);
    if let Ok(canonical) = std::fs::canonicalize(&lexical) {
        return Some(canonical);
    }
    let mut tail = Vec::new();
    let mut cursor = lexical.as_path();
    while let Some(parent) = cursor.parent() {
        let Some(name) = cursor.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        if let Ok(mut canonical_parent) = std::fs::canonicalize(parent) {
            for part in tail.into_iter().rev() {
                canonical_parent.push(part);
            }
            return Some(canonical_parent);
        }
        cursor = parent;
    }
    Some(lexical)
}

/// Removes `.` and resolves `..` lexically without touching the filesystem.
fn lexically_normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                let _popped = normalized.pop();
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                normalized.push(component.as_os_str());
            }
        }
    }
    normalized
}

/// Canonicalizes a disk request's root path into a stable UTF-8 key so `/r`, `/r/`, `./r`, and
/// symlinked aliases resolve to the same root entry without false splits.
pub(super) fn canonical_root_key(path: &Path) -> Option<RootPath> {
    // Reject non-UTF-8 raw paths up front so `PipelineService` surfaces `PathNotText`.
    let _raw_utf8 = path.to_str()?;
    let normalized = canonical_or_lexical(path)?;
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
