//! Public `Linter` and `WorkerPool` types for `query run`.

use super::connections::DefaultScheduler;
use core::fmt;
use ryo_query::WorkerCount;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::outbound::scheduler::factory::SharedPoolConnection;
use std::sync::Arc;

/// Worker pool and concurrency count chosen by the caller for query execution.
///
/// The SDK never creates a global pool; callers construct a pool once via [`From<Workers>`],
/// [`TryFrom<Workers>`], [`WorkerPool::try_default`], [`WorkerPool::with_workers`],
/// [`WorkerPool::current_thread`], [`WorkerPool::over`], or [`WorkerPool::over_shared`].
pub struct WorkerPool<S = DefaultScheduler> {
    /// Shareable handle to the underlying scheduler.
    pub(super) scheduler: Arc<S>,
    /// Worker concurrency count advertised to closed cross-file spreads.
    pub(super) workers: WorkerCount,
    /// Owned Rayon pool connection retained for re-binding into `Linter::instrumented`'s kit when
    /// constructed via the uninstrumented `From<Workers>` / `TryFrom<Workers>` paths.
    pub(super) rebindable_connection: Option<SharedPoolConnection>,
}

impl<S> WorkerPool<S> {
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

/// Composed Ryo query executor wired once at construction and safe to share across threads.
///
/// `Linter` exposes only [`Linter::new`], [`Linter::instrumented`], and [`Linter::lint`]:
///
/// ```
/// use ryo::query::{InstrumentsOff, LanguageRegistrations, Linter, WorkerPool, cache};
///
/// let linter = Linter::new(
///     LanguageRegistrations::default(),
///     WorkerPool::current_thread(InstrumentsOff),
///     cache::off(),
/// );
/// assert!(linter.lint(Vec::new()).is_empty());
/// ```
///
/// Calling non-existent lifecycle methods such as `prepare` is refused at compile time:
///
/// ```compile_fail
/// use ryo::query::{InstrumentsOff, LanguageRegistrations, Linter, WorkerPool, cache};
///
/// let linter = Linter::new(
///     LanguageRegistrations::default(),
///     WorkerPool::current_thread(InstrumentsOff),
///     cache::off(),
/// );
/// let _ = linter.prepare();
/// ```
pub struct Linter {
    /// Measured, root-dispatched query use case constructed once in `new` or `instrumented`.
    // ignore: idiomatic.arch/no-dyn-trait - erases caller's Cache, Scheduler, Instruments, and SessionReport choices behind non-generic Linter
    pub(super) inner: Box<dyn QueryUseCase>,
}

impl fmt::Debug for Linter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(Linter)).finish_non_exhaustive()
    }
}
