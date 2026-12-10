//! Public `Linter`, `WorkerPool`, and report types for `query run`.

use super::connections::DefaultScheduler;
use core::fmt;
use ryo_query::WorkerCount;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use std::sync::Arc;

/// Worker pool and concurrency count chosen by the caller for query execution.
///
/// The SDK never creates a global pool; callers construct a pool once via [`From<Workers>`],
/// [`WorkerPool::try_default`], [`WorkerPool::current_thread`], or [`WorkerPool::over`].
pub struct WorkerPool<S = DefaultScheduler> {
    /// Shareable handle to the underlying scheduler.
    pub(super) scheduler: Arc<S>,
    /// Worker concurrency count advertised to closed cross-file spreads.
    pub(super) workers: WorkerCount,
}

impl<S> Clone for WorkerPool<S> {
    fn clone(&self) -> Self {
        Self {
            scheduler: Arc::clone(&self.scheduler),
            workers: self.workers,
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
/// `Linter` intentionally exposes only [`Linter::new`], [`Linter::instrumented`], and
/// [`Linter::lint`] (no `prepare` or `retire` methods):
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
    /// Measured, root-switched query use case constructed once in `new` or `instrumented`.
    // ignore: idiomatic.arch/no-dyn-trait - erases caller's Cache, Scheduler, Instruments, and SessionReport choices behind non-generic Linter
    pub(super) inner: Box<dyn QueryUseCase>,
}

impl fmt::Debug for Linter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(Linter)).finish_non_exhaustive()
    }
}
