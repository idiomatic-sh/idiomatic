//! Public `Linter` and `Runner` types for `query run`.

use core::fmt;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::rows::errors::RowsError;
use ryo_query::inbound::use_cases::rows::types::{RunReport, RunRequest};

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

/// Internal object-safe execution boundary erased behind [`Runner`].
pub(super) trait RunExecutor: Send + Sync {
    /// Executes one validated tabular query request and returns its [`RunReport`].
    ///
    /// # Errors
    ///
    /// Returns [`RowsError`] on non-UTF-8 paths, query validation/execution failures, memory budget
    /// refusals, or port I/O errors.
    fn run(&self, request: RunRequest) -> Result<RunReport, RowsError>;
}

/// Composed tabular RyoQL query runner wired once at construction and safe to share across threads.
///
/// ```
/// use ryo::query::{InstrumentsOff, LanguageRegistrations, MemoryBudget, Runner, WorkerPool};
///
/// let _runner = Runner::new(
///     LanguageRegistrations::default(),
///     WorkerPool::current_thread(InstrumentsOff),
///     MemoryBudget::Unbounded,
/// );
/// ```
pub struct Runner {
    /// Composed tabular run executor built once in `new` or `instrumented`.
    // ignore: idiomatic.arch/no-dyn-trait - erases caller's Scheduler, MemoryPort, and Instruments choices behind non-generic Runner
    pub(super) inner: Box<dyn RunExecutor>,
}

impl fmt::Debug for Runner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(Runner)).finish_non_exhaustive()
    }
}
