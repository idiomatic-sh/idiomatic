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
