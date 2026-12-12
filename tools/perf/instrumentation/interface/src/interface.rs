use crate::{MeasurementCount, OutcomeName, PointName};

/// Observes an operation through an adapter selected by its caller.
pub trait Instruments: Clone + Send + Sync + 'static {
    /// State returned by an entry and consumed by its corresponding exit.
    type Start;

    /// Open the named span on the current thread.
    #[track_caller]
    fn enter(&self, point: PointName) -> Self::Start;

    /// Close the most recently opened span on its originating thread.
    ///
    /// Names distinguish the counts. An empty slice reports no counts. A named zero is an observation.
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]);

    /// Record one occurrence of the named outcome at a point.
    fn outcome(&self, point: PointName, outcome: OutcomeName);
}
