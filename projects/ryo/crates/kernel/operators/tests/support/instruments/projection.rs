//! Compose an independently observed caller and a priced scalar in one projection.
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName, recording::Recorder};
use ryo_replay::{ComponentKit, RecordingKit, ReplayError};

/// The single enclosing physical operation of the captured spelling workloads.
pub(crate) const SELECT: &str =
    "ryo_operators::operator_catalog::collections::operators::select::item::run";

/// Keep the projection visible without charging its setup and publication to the scalar.
#[derive(Clone)]
pub(crate) struct ProjectionKit {
    /// Caller spans are checked independently of the component timing.
    caller: Recorder,
    /// Every other dispatch must be the single captured writer.
    writer: ComponentKit,
}
impl ProjectionKit {
    /// Install separate observations for this invocation.
    pub(crate) fn new(kit: &RecordingKit) -> Self {
        Self {
            caller: Recorder::default(),
            writer: kit.component(),
        }
    }
    /// Verify the physical caller even when the writer itself returned the expected text.
    pub(crate) fn verify_caller(&self) -> Result<(), ReplayError> {
        let snapshot = self
            .caller
            .snapshot()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let calls = snapshot
            .threads
            .values()
            .filter_map(|thread| thread.points.get(SELECT))
            .map(|point| point.calls)
            .sum::<u64>();
        if calls != 1 {
            return Err(ReplayError::new(format!(
                "expected one enclosing select, observed {calls}"
            )));
        }
        Ok(())
    }
}
impl Instruments for ProjectionKit {
    type Start = <ComponentKit as Instruments>::Start;
    fn enter(&self, point: PointName) -> Self::Start {
        self.writer.enter(point)
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        self.writer.leave(start, counts);
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.writer.outcome(point, outcome);
    }
    fn measure<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        if <&str>::from(point) == SELECT {
            self.caller.measure(point, operation)
        } else {
            self.writer.measure(point, operation)
        }
    }
}
