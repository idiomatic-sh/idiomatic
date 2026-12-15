//! Reusable SDK lint handle.
use super::constants::{COUNT_ROWS_IN, COUNT_ROWS_OUT, POINT_LINTER_LINT, POINT_LINTER_NEW};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{self, CountAmount, CountName, Instruments, MeasurementCount, PointName};

/// Composed Ryo query executor wired once at construction and safe to share across threads.
///
/// `Linter` exposes only [`Linter::new`], [`Linter::instrumented`], and [`Linter::lint`]:
///
/// ```
/// use ryo::query::{InstrumentsOff, LanguageRegistrations, Linter, WorkerPool, CacheAdapter};
///
/// let linter = Linter::new(
///     LanguageRegistrations::instrumented(instrumentation::Off),
///     WorkerPool::current_thread(InstrumentsOff),
///     CacheAdapter::off(),
/// );
/// assert!(linter.lint(Vec::new()).is_empty());
/// ```
///
/// Calling non-existent lifecycle methods such as `prepare` is refused at compile time:
///
/// ```compile_fail,E0599
/// use ryo::query::{InstrumentsOff, LanguageRegistrations, Linter, WorkerPool, CacheAdapter};
///
/// let linter = Linter::new(
///     LanguageRegistrations::instrumented(instrumentation::Off),
///     WorkerPool::current_thread(InstrumentsOff),
///     CacheAdapter::off(),
/// );
/// let _ = linter.prepare();
/// ```
pub struct Linter<U> {
    /// Measured, root-dispatched query use case constructed once in `new` or `instrumented`.
    pub(crate) inner: U,
}

impl<U> Debug for Linter<U> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(Linter)).finish_non_exhaustive()
    }
}

/// Drop guard guaranteeing `Instruments::leave` runs even if the wrapped query panics.
pub(super) struct LintLeaveGuard<'a, K: Instruments> {
    /// Measuring kit owning the entered span.
    pub(super) kit: &'a K,
    /// Active start token, taken once when leaving.
    pub(super) start: Option<K::Start>,
    /// Input request count.
    pub(super) rows_in: CountAmount,
    /// Output answer count (0 if unwinding due to a panic).
    pub(super) rows_out: CountAmount,
}

/// Closed instrumentation counter vocabulary emitted by SDK `Linter::lint`.
#[derive(Clone, Copy, Debug)]
enum SdkRunCount {
    /// Number of input query requests entering `Linter::lint`.
    RowsIn,
    /// Number of output query reports leaving `Linter::lint`.
    RowsOut,
}

impl From<SdkRunCount> for CountName {
    fn from(count: SdkRunCount) -> Self {
        match count {
            SdkRunCount::RowsIn => const { instrumentation::count_literal(COUNT_ROWS_IN) },
            SdkRunCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
}

impl<K: Instruments> Drop for LintLeaveGuard<'_, K> {
    fn drop(&mut self) {
        if let Some(start) = self.start.take() {
            self.kit.leave(
                start,
                &[
                    MeasurementCount {
                        name: CountName::from(SdkRunCount::RowsIn),
                        value: self.rows_in,
                    },
                    MeasurementCount {
                        name: CountName::from(SdkRunCount::RowsOut),
                        value: self.rows_out,
                    },
                ],
            );
        }
    }
}

/// Construction and dispatch points measured by the registered SDK linter.
pub(crate) enum LintPoint {
    /// Registration of the full lint graph.
    Registration,
    /// One nonempty lint batch.
    Dispatch,
}
impl From<LintPoint> for PointName {
    fn from(point: LintPoint) -> Self {
        match point {
            LintPoint::Registration => const { instrumentation::point_literal(POINT_LINTER_NEW) },
            LintPoint::Dispatch => const { instrumentation::point_literal(POINT_LINTER_LINT) },
        }
    }
}
