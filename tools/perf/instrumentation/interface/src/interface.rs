use crate::{MeasurementCount, OutcomeName, PointName};
use std::marker::PhantomData;

struct Span<'a, I: Instruments> {
    instruments: &'a I,
    start: Option<I::Start>,
    // Even adapters with Send tokens must close on the opening thread.
    thread_bound: PhantomData<*const ()>,
}

impl<I: Instruments> Drop for Span<'_, I> {
    #[inline]
    fn drop(&mut self) {
        if let Some(start) = self.start.take() {
            self.instruments.leave(start, &[]);
        }
    }
}

/// Observes an operation through an adapter selected by its caller.
pub trait Instruments: Clone + Send + Sync + 'static {
    /// State returned by an entry and consumed by its corresponding exit.
    type Start;

    /// Open the named span on the current thread.
    #[track_caller]
    fn enter(&self, point: PointName) -> Self::Start;

    /// Open a span now and close it without counts when the guard drops, even on unwind.
    /// Keep guards on the opening thread and drop nested guards in reverse order.
    /// Drop any iterator that owns a guard before leaving its enclosing span.
    /// Closing a span during unwinding reports the call without a success or failure outcome.
    ///
    /// ```
    /// use instrumentation::{Instruments, Off, point_literal};
    /// let guard = Off.span(point_literal(b"scan"));
    /// drop(guard);
    /// ```
    ///
    /// ```compile_fail,E0277
    /// use instrumentation::{Instruments, Off, point_literal};
    /// let guard = Off.span(point_literal(b"scan"));
    /// std::thread::spawn(move || drop(guard));
    /// ```
    #[must_use = "keep the guard alive for the duration of the span"]
    #[track_caller]
    #[inline]
    fn span(&self, point: PointName) -> impl Drop + '_ {
        Span {
            instruments: self,
            start: Some(self.enter(point)),
            thread_bound: PhantomData,
        }
    }

    /// Measure a synchronous operation with no additional counters at its production call site.
    #[track_caller]
    #[inline]
    fn measure<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.measure_with_counts(point, &[], operation)
    }

    /// Measure one component dispatched by a lending callback, including its child work.
    /// A recorder can distinguish this dispatch from ordinary spans before or inside the callback.
    #[track_caller]
    #[inline]
    fn measure_component<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        self.measure_with_counts(point, counts, operation)
    }

    /// Run a fine-grained operation that only an explicitly interested observer should time.
    ///
    /// A shared outer measurement can include millions of such calls. By default the
    /// operation runs once without opening a span. An observer can override this method
    /// to measure selected calls at the original caller's source location.
    #[track_caller]
    #[inline]
    fn measure_leaf<T>(&self, _point: PointName, operation: impl FnOnce() -> T) -> T {
        operation()
    }

    /// Measure a fallible call and report one `Succeeded` or `Failed` outcome.
    ///
    /// # Errors
    /// Returns the original error when the operation fails.
    #[track_caller]
    #[inline]
    fn measure_result<T, E>(
        &self,
        point: PointName,
        operation: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        self.measure(point, || {
            let result = operation();
            self.outcome(
                point,
                if result.is_ok() {
                    const { crate::outcome_literal(b"Succeeded") }
                } else {
                    const { crate::outcome_literal(b"Failed") }
                },
            );
            result
        })
    }

    /// Measure a synchronous operation with counters known at its production call site.
    #[track_caller]
    #[inline]
    fn measure_with_counts<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        let start = self.enter(point);
        let result = operation();
        self.leave(start, counts);
        result
    }

    /// Close the most recently opened span on its originating thread.
    ///
    /// Names distinguish the counts. An empty slice reports no counts. A named zero is an observation.
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]);

    /// Record one occurrence of the named outcome at a point.
    fn outcome(&self, point: PointName, outcome: OutcomeName);
}
