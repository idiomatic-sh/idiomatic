//! Add Ryo's two timing observations to the shared instrumentation recorder.
use crate::{
    artifacts::{Calls, ObservationAmount, PointCounts, RecordedName},
    capture::Capture,
    collector,
    error::{ReplayError, ReplayProblem},
    operation::OperationId,
};
use instrumentation::{
    Instruments, MeasurementCount, OutcomeName, PointName,
    recording::{Recorder, Snapshot},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

/// Typed kit injected into a Ryo replay. Its clones share the active sample.
#[derive(Clone, Debug, Default)]
pub struct RecordingKit(Arc<Mutex<SampleRecording>>);

/// Clocks accumulate on the observation's originating thread.
#[derive(Debug, Default)]
struct SampleRecording {
    /// Record count names, units and outcomes through the shared implementation.
    recorder: Recorder,
    /// Durations for each stable Ryo point, inclusive of nested observations.
    duration: BTreeMap<RecordedName, PointDuration>,
}

/// Time spent across completed calls to a single point.
#[derive(Debug, Default)]
struct PointDuration {
    /// Monotonic elapsed duration.
    wall: Duration,
    /// CPU duration measured on the entering thread.
    cpu: Duration,
}

/// Token returned at the start of a timed production operation.
#[derive(Debug)]
pub struct RecordingStart {
    /// Opaque token validated by its originating recorder.
    start: <Recorder as Instruments>::Start,
    /// Stable Ryo point associated with this interval.
    point: PointName,
    /// The two readings taken on entry.
    clock: collector::SampleClock,
}

impl Instruments for RecordingKit {
    type Start = RecordingStart;

    fn enter(&self, point: PointName) -> Self::Start {
        let recording = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        RecordingStart {
            start: recording.recorder.enter(point),
            point,
            clock: collector::start(),
        }
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let elapsed = collector::elapsed(&start.clock);
        let mut recording = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        recording.recorder.leave(start.start, counts);
        let duration = recording
            .duration
            .entry(RecordedName(<&str>::from(start.point).into()))
            .or_default();
        duration.wall += elapsed.wall;
        duration.cpu += elapsed.cpu;
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .recorder
            .outcome(point, outcome);
    }
}

/// Counts and timings in the existing Ryo report representation.
#[derive(Debug, Default)]
pub(crate) struct ObservedPoint {
    /// Verified logical totals aggregated across participating threads.
    pub counts: PointCounts,
    /// Sum of inclusive elapsed durations on participating threads.
    pub wall: Duration,
    /// Sum of inclusive CPU durations on participating threads.
    pub cpu: Duration,
}

/// Sorted Ryo report. The underlying recorder keeps the original per-thread evidence.
#[derive(Default)]
pub(crate) struct Observations {
    /// Counts and timings by point.
    pub points: BTreeMap<RecordedName, ObservedPoint>,
    /// Named outcomes by point and name.
    pub outcomes: BTreeMap<RecordedOutcome, Calls>,
}

/// A tool-defined outcome attributed to one point.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RecordedOutcome {
    /// Point which produced this outcome.
    pub point: RecordedName,
    /// Outcome name supplied by the application.
    pub label: RecordedName,
}

impl Observations {
    /// Combine checked per-thread quantities while retaining independently reported outcomes.
    fn from_snapshot(snapshot: &Snapshot) -> Result<Self, ReplayError> {
        let mut result = Observations::default();
        let mut points: Vec<_> = snapshot.threads.values().flat_map(|thread| &thread.points).collect();
        points.sort_unstable_by_key(|(point, _)| **point);
        for (&point, captured) in points {
                let name = RecordedName(point.into());
                let total = result.points.entry(name.clone()).or_default();
                total.counts.calls.0 = total
                    .counts
                    .calls
                    .0
                    .checked_add(captured.calls)
                    .ok_or(ReplayProblem::InvalidCountSet)?;
                for (&counter, &amount) in &captured.counts {
                    let quantity = total
                        .counts
                        .named
                        .entry(RecordedName(counter.into()))
                        .or_default();
                    *quantity = ObservationAmount::from(
                        u64::from(*quantity)
                            .checked_add(amount)
                            .ok_or(ReplayProblem::InvalidCountSet)?,
                    );
                }
                for (&outcome, &amount) in &captured.outcomes {
                    let calls = result
                        .outcomes
                        .entry(RecordedOutcome {
                            point: name.clone(),
                            label: RecordedName(outcome.into()),
                        })
                        .or_default();
                    calls.0 = calls
                        .0
                        .checked_add(amount)
                        .ok_or(ReplayProblem::InvalidCountSet)?;
                }
        }
        Ok(result)
    }

    /// Compare point names, count names and quantities with the independent case oracle.
    pub(crate) fn verify(
        &self,
        capture: &Capture,
        operation: OperationId,
    ) -> Result<(), ReplayError> {
        capture.reference().check_points(
            operation,
            &self
                .points
                .iter()
                .filter(|(_, point)| point.counts.calls.0 != 0)
                .map(|(name, point)| (name, &point.counts))
                .collect(),
        )
    }
}

impl RecordingKit {
    /// Begin a fresh sample after case preparation, retaining the handle used by the prepared state.
    pub(crate) fn begin_sample(&self) {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = SampleRecording::default();
    }
    /// Verify a witness against an independent capture before entering the timing interval.
    ///
    /// # Errors
    ///
    /// An invalid recording or a different set of points/counts fails the replay.
    pub fn verify_points(
        &self,
        capture: &Capture,
        operation: OperationId,
    ) -> Result<(), ReplayError> {
        self.observations()?.verify(capture, operation)
    }
    /// Translate the shared recorder's validated per-thread snapshot for the existing Ryo report.
    pub(crate) fn observations(&self) -> Result<Observations, ReplayError> {
        let recording = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let snapshot = recording
            .recorder
            .snapshot()
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let mut result = Observations::from_snapshot(&snapshot)?;
        for (point, duration) in &recording.duration {
            let total = result.points.entry(point.clone()).or_default();
            total.wall = duration.wall;
            total.cpu = duration.cpu;
        }
        Ok(result)
    }
}

/// Verify the complete point and named-counter inventory from a profiled Ryo workload.
///
/// # Errors
///
/// Reports mismatches against the reference or an overflow while combining workers.
pub fn verify_snapshot(
    capture: &Capture,
    operation: OperationId,
    snapshot: &Snapshot,
) -> Result<(), ReplayError> {
    Observations::from_snapshot(snapshot)?.verify(capture, operation)
}
