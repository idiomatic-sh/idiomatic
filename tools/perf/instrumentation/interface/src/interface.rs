use crate::{MeasurementCount, OutcomeName, PointName};

/// Observes an operation through an adapter selected by its caller.
pub trait Instruments: Clone + Send + Sync + 'static {
    /// State returned by an entry and consumed by its corresponding exit.
    type Start;

    /// Open the named span on the current thread.
    #[track_caller]
    fn enter(&self, point: PointName) -> Self::Start;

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
