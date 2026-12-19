//! Add Ryo's two timing observations to the shared instrumentation recorder.
use crate::{
    artifacts::{ObservationAmount, PointCounts, RecordedName},
    capture::Capture,
    collector,
    error::{ReplayError, ReplayProblem},
    operation::OperationId,
    report::{checks::OracleChecks, reference::point_checks},
};
use instrumentation::{
    Instruments, MeasurementCount, OutcomeName, PointName, PullPoint,
    recording::{Recorder, Snapshot},
};
use std::{
    collections::BTreeMap,
    panic::Location,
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
    /// Source of the first instrumented production call after sample preparation.
    first_entry: Option<&'static str>,
    /// First point opened and most recent point closed across the measured sample.
    extent: SpanExtent,
    /// A lending port may bracket just the dispatched production call within a longer visit.
    boundary: Option<Lent>,
    /// Sequential calls isolated from their enclosing workload.
    batch: Option<Batch>,
    /// Reference checks explicitly requested by the case before the sample starts.
    audits: ReferenceAudit,
    /// Durations for each stable Ryo point, inclusive of nested observations.
    duration: BTreeMap<RecordedName, PointDuration>,
}

/// A once-called point encloses the sample when it opens first and closes last.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SpanExtent {
    /// First point entered after the sample starts.
    first: Option<PointName>,
    /// Most recently completed point.
    last: Option<PointName>,
}

/// One synchronous component dispatch reached through a lending callback.
#[derive(Debug, Default)]
struct Lent {
    /// Thread currently executing the component.
    owner: Option<std::thread::ThreadId>,
    /// Every component dispatch, including unexpected siblings.
    calls: usize,
    /// Completed point whose inclusive clocks price the sample.
    point: Option<PointName>,
}

/// A batch prices one named production span per logical operation.
#[derive(Debug, Default)]
struct Batch {
    /// Selected point, fixed by the composition root.
    point: Option<PointName>,
    /// Two different configured points cannot define one component batch.
    conflicting_selection: bool,
    /// Number of dispatches through the selected kit.
    calls: u64,
    /// Only one call may be active at a time.
    active: bool,
    /// Overlapping calls or mixed selections cannot produce a valid series.
    invalid: bool,
}

/// How a replay selects its production dispatch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Selection {
    /// A standalone operation using the ordinary measurement API.
    Operation,
    /// An explicitly marked dispatch in a visit that also measures worker operations.
    Lending,
    /// A particular production span, including a nested one.
    Named(PointName),
    /// A sequence of disjoint spans with the same name.
    Batch(PointName),
}

/// Recorder for a component reached through a lending callback. Setup and decoding run outside
/// its measurement. Select either one lending dispatch or one named enclosing production span.
#[derive(Clone, Debug)]
pub struct ComponentKit(RecordingKit, Selection);

impl ComponentKit {
    /// Whether a point belongs to the component executing on the calling thread.
    fn active(&self, point: PointName) -> bool {
        if let Selection::Named(selected) | Selection::Batch(selected) = self.1 {
            return point == selected;
        }
        let recording = self
            .0
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        recording.boundary.as_ref().and_then(|scope| scope.owner)
            == Some(std::thread::current().id())
    }

    /// Register a named dispatch without treating enclosing services as item calls.
    fn begin(&self, point: PointName) -> bool {
        if !self.active(point) {
            return false;
        }
        if let Selection::Batch(selected) = self.1 {
            let mut state = self
                .0
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let batch = state.batch.get_or_insert_with(Batch::default);
            batch.invalid |= batch.active || batch.point != Some(selected);
            batch.active = true;
            batch.calls += 1;
        }
        if matches!(self.1, Selection::Named(_)) {
            // A named span is a single dispatch too. The recorder checks completion
            // and the suite uses its component clock to verify the declared count.
            let mut state = self
                .0
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let scope = state.boundary.get_or_insert_with(Lent::default);
            scope.calls += 1;
            scope.point = Some(point);
        }
        true
    }
}

impl Instruments for ComponentKit {
    type Start = Option<RecordingStart>;

    fn enter(&self, point: PointName) -> Self::Start {
        if !self.begin(point) {
            return None;
        }
        Some(self.0.enter(point))
    }

    fn enter_pull(&self, point: PullPoint) -> Self::Start {
        if !self.begin(point.name()) {
            return None;
        }
        Some(self.0.enter_pull(point))
    }

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        // A row-level call cannot claim its parent's lending dispatch. Only the
        // explicitly selected point uses the existing single-dispatch checks.
        if matches!(self.1, Selection::Named(selected) | Selection::Batch(selected) if selected == point)
        {
            self.measure(point, operation)
        } else {
            operation()
        }
    }

    fn measure_result<T, E>(
        &self,
        point: PointName,
        operation: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        if self.begin(point) {
            self.0.measure_result(point, operation)
        } else {
            operation()
        }
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if let Some(start) = start {
            self.0.leave(start, counts);
        }
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        if self.active(point) {
            self.0.outcome(point, outcome);
        }
    }

    fn measure_with_counts<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        if self.1 == Selection::Operation {
            return self.measure_component(point, counts, operation);
        }
        let start = self.enter(point);
        let result = operation();
        self.leave(start, counts);
        result
    }

    fn measure_component<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        if matches!(self.1, Selection::Named(_) | Selection::Batch(_)) {
            let start = self.enter(point);
            let result = operation();
            self.leave(start, counts);
            return result;
        }
        let previous = {
            let mut state = self
                .0
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let scope = state.boundary.get_or_insert_with(Lent::default);
            scope.calls += 1;
            scope.owner.replace(std::thread::current().id())
        };
        let start = self.0.enter(point);
        let result = operation();
        self.0.leave(start, counts);
        let mut state = self
            .0
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(scope) = &mut state.boundary {
            scope.owner = previous;
            scope.point = Some(point);
        }
        result
    }
}

/// Preserve reference comparisons only while the suite is preparing a case.
#[derive(Debug, Default)]
enum ReferenceAudit {
    /// Standalone validation and measured operations keep no diagnostic history.
    #[default]
    Disabled,
    /// Retain each verification requested by the case for the preparation report.
    Collect(Vec<AuditRecord>),
}

/// Checks collected by the case against a separately named reference operation.
#[derive(Debug)]
pub(crate) struct AuditRecord {
    /// Captured operation used by this witness.
    pub operation: OperationId,
    /// Each independently judged reference requirement.
    pub checks: OracleChecks,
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
/// Its calling-thread CPU mark prevents transferring an open interval to any other thread.
///
/// ```compile_fail,E0277
/// fn assert_send<T: Send>() {}
/// assert_send::<ryo_replay::RecordingStart>();
/// ```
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
        self.enter_at(point, Location::caller())
    }

    fn enter_pull(&self, point: PullPoint) -> Self::Start {
        self.enter_at(point.name(), point.location())
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let elapsed = collector::elapsed(&start.clock);
        let mut recording = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        recording.recorder.leave(start.start, counts);
        recording.extent.last = Some(start.point);
        if let Some(batch) = &mut recording.batch {
            batch.invalid |= !batch.active || batch.point != Some(start.point);
            batch.active = false;
        }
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
    /// Source of the first entry in the measured run.
    pub first_entry: Option<&'static str>,
    /// Boundary points of this sample.
    pub extent: SpanExtent,
    /// Clocks of the sole production operation when its enclosing call lends setup state.
    pub component_elapsed: Option<collector::Elapsed>,
    /// Selected production point and number of individually clocked calls.
    pub batch: Option<(PointName, u64)>,
    /// Counts and timings by point.
    pub points: BTreeMap<RecordedName, ObservedPoint>,
}

impl Observations {
    /// Combine checked per-thread quantities while retaining independently reported outcomes.
    fn from_snapshot(snapshot: &Snapshot) -> Result<Self, ReplayError> {
        let mut result = Observations::default();
        let mut points: Vec<_> = snapshot
            .threads
            .values()
            .flat_map(|thread| &thread.points)
            .collect();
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
                let calls = total
                    .counts
                    .outcomes
                    .entry(RecordedName(outcome.into()))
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
    fn point_checks(&self, capture: &Capture, operation: OperationId) -> OracleChecks {
        point_checks(
            capture.reference(),
            operation,
            &self
                .points
                .iter()
                .map(|(name, point)| (name, &point.counts))
                .collect(),
        )
    }

    /// A component whose complete inventory is one call can always use the production clocks.
    /// For a multi-point lending callback the scoped adapter identifies its enclosing call.
    pub(crate) fn measured_component(
        &self,
        capture: &Capture,
        id: OperationId,
    ) -> Option<collector::Elapsed> {
        if let Some(name) = capture.reference().entry_clocks.get(<&str>::from(id)) {
            let point = self.points.get(name)?;
            return Some(collector::Elapsed {
                wall: point.wall,
                cpu: point.cpu,
            });
        }
        if let Some(elapsed) = self.component_elapsed {
            return Some(elapsed);
        }
        if !capture
            .reference()
            .components
            .contains_key(<&str>::from(id))
        {
            return None;
        }
        let mut observed = self.points.values();
        let point = observed.next()?;
        if observed.next().is_some() || point.counts.calls.0 != 1 {
            return None;
        }
        Some(collector::Elapsed {
            wall: point.wall,
            cpu: point.cpu,
        })
    }

    /// Compare the originating production source to the exact file owned by the registration.
    pub(crate) fn verify_source(&self, source: &std::path::Path) -> Result<(), ReplayError> {
        let expected = source.canonicalize()?;
        let entered = self.first_entry.and_then(|entry| {
            // Rustc can report a workspace-relative file while Cargo runs in the member crate.
            std::env::current_dir()
                .ok()?
                .ancestors()
                .find_map(|root| root.join(entry).canonicalize().ok())
        });
        if entered.as_ref() == Some(&expected) {
            Ok(())
        } else {
            Err(ReplayError::new(format!(
                "expected first production entry in {}, observed {entered:?}",
                expected.display()
            )))
        }
    }

    /// Verify the captured work and independent production entry of this measured operation.
    pub(crate) fn checks(&self, capture: &Capture, operation: OperationId) -> OracleChecks {
        let mut checks = self.point_checks(capture, operation);
        let batch = capture
            .reference()
            .batch_clocks
            .get(<&str>::from(operation));
        if batch.is_some() || self.batch.is_some() {
            let selected = self
                .batch
                .zip(batch)
                .is_some_and(|((actual, _), expected)| <&str>::from(actual) == expected.0.as_ref());
            checks.check(
                "component-batch-clock",
                if selected {
                    Ok(())
                } else {
                    Err(ReplayError::new(
                        "batch selection does not match the captured component clock",
                    ))
                },
            );
        }
        // A single dispatch can never price a batch, even when its point counts match.
        if self.measured_component(capture, operation).is_some() {
            let calls = self.batch.map_or(1, |(_, count)| count);
            let result = match capture.operation_count(operation) {
                Ok(_)
                    if !capture
                        .reference()
                        .components
                        .contains_key(<&str>::from(operation)) =>
                {
                    Err(ReplayError::new(
                        "component dispatch requires a declared production source",
                    ))
                }
                Ok(count) if count == calls => Ok(()),
                Ok(count) => Err(ReplayError::new(format!(
                    "declared {count} operations for {calls} measured component dispatches"
                ))),
                Err(error) => Err(error),
            };
            checks.check("component-dispatch-count", result);
        }
        if let Some(name) = capture
            .reference()
            .entry_clocks
            .get(<&str>::from(operation))
        {
            let first = self.extent.first.map(<&str>::from);
            let last = self.extent.last.map(<&str>::from);
            checks.check(
                "component-clock",
                if self.batch.is_none() && first == Some(name.0.as_ref()) && last == first {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected enclosing point {name}, observed first={first:?} last={last:?}"
                    )))
                },
            );
        }
        if let Some(source) = capture.reference().components.get(<&str>::from(operation)) {
            checks.check("component-entry", self.verify_source(source));
        }
        checks
    }
}

impl RecordingKit {
    /// Record the first production entry, including the origin of a lazy stream.
    fn enter_at(&self, point: PointName, site: &'static Location<'static>) -> RecordingStart {
        let mut recording = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if recording.first_entry.is_none() {
            recording.first_entry = Some(site.file());
            recording.extent.first = Some(point);
        }
        RecordingStart {
            start: recording.recorder.enter(point),
            point,
            clock: collector::start(),
        }
    }

    /// Observe a single standalone operation measured through the ordinary measurement API.
    #[must_use]
    pub fn component(&self) -> ComponentKit {
        let _scope = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .boundary
            .get_or_insert_with(Lent::default);
        ComponentKit(self.clone(), Selection::Operation)
    }

    /// Select only an explicit component dispatch, while retaining its nested measurements.
    #[must_use]
    pub fn lending(&self) -> ComponentKit {
        let mut component = self.component();
        component.1 = Selection::Lending;
        component
    }

    /// Observe this production point alone, preserving its real source and inclusive clocks.
    /// The enclosing visit and its other operations still execute to verify the final result.
    #[must_use]
    pub fn at_point(&self, name: &'static str) -> ComponentKit {
        let mut component = self.component();
        component.1 = Selection::Named(PointName::from(name));
        component
    }

    /// Sum the inclusive production clocks of sequential calls to this point.
    /// The sample must match both the captured point count and the logical operation count.
    /// Declare this operation and point in the capture's `[batch_clocks]` table.
    /// Overlap invalidates a sample. Selecting a second point invalidates this kit
    /// across sample resets. Use a new recording kit for a different selection.
    #[must_use]
    pub fn at_batch_point(&self, name: &'static str) -> ComponentKit {
        let point = PointName::from(name);
        let mut state = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let batch = state.batch.get_or_insert_with(Batch::default);
        batch.conflicting_selection |= batch.point.is_some_and(|old| old != point);
        batch.point = Some(point);
        ComponentKit(self.clone(), Selection::Batch(point))
    }

    /// Capture preparation checks for this suite invocation only.
    pub(crate) fn for_replay() -> Self {
        Self(Arc::new(Mutex::new(SampleRecording {
            audits: ReferenceAudit::Collect(Vec::new()),
            ..SampleRecording::default()
        })))
    }
    /// Verify that the active sample produced no instrumented calls or outcomes.
    ///
    /// # Errors
    ///
    /// Reports unexpected or unfinished observations left by a workload that should be quiet.
    pub fn verify_quiet(&self) -> Result<(), ReplayError> {
        if self.observations()?.points.is_empty() {
            Ok(())
        } else {
            Err(ReplayProblem::UnexpectedObservations.into())
        }
    }

    /// Begin a fresh sample after case preparation, retaining the handle used by the prepared state.
    pub(crate) fn begin_sample(&self) {
        let mut state = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let boundary = state.boundary.as_ref().map(|_| Lent::default());
        let batch = state.batch.as_ref().map(|old| Batch {
            point: old.point,
            conflicting_selection: old.conflicting_selection,
            ..Batch::default()
        });
        *state = SampleRecording {
            boundary,
            batch,
            ..SampleRecording::default()
        };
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
        let checks = match self.observations() {
            Ok(observed) => observed.checks(capture, operation),
            Err(error) => {
                let mut checks = OracleChecks::default();
                checks.recording_error(error);
                checks
            }
        };
        let result = checks.finish();
        let mut state = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let ReferenceAudit::Collect(records) = &mut state.audits {
            records.push(AuditRecord { operation, checks });
        }
        result
    }
    /// Drain reference comparisons before the sample recorder is reset.
    pub(crate) fn take_audits(&self) -> Vec<AuditRecord> {
        let mut state = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match std::mem::take(&mut state.audits) {
            ReferenceAudit::Disabled => Vec::new(),
            ReferenceAudit::Collect(records) => records,
        }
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
        result.first_entry = recording.first_entry;
        result.extent = recording.extent;
        for (point, duration) in &recording.duration {
            let total = result.points.entry(point.clone()).or_default();
            total.wall = duration.wall;
            total.cpu = duration.cpu;
        }
        if let Some(batch) = &recording.batch {
            let selected = batch
                .point
                .and_then(|point| result.points.get(&RecordedName(<&str>::from(point).into())));
            let Some(point) = selected else {
                return Err(ReplayError::new(
                    "batch replay did not complete the selected point",
                ));
            };
            if batch.conflicting_selection
                || batch.active
                || batch.invalid
                || batch.calls == 0
                || recording.boundary.is_some()
                || result.points.len() != 1
                || point.counts.calls.0 != batch.calls
            {
                return Err(ReplayError::new(
                    "batch replay requires sequential calls to one selected point",
                ));
            }
            result.batch = batch.point.map(|name| (name, batch.calls));
            result.component_elapsed = Some(collector::Elapsed {
                wall: point.wall,
                cpu: point.cpu,
            });
        }
        if let Some(Lent {
            owner,
            calls,
            point,
        }) = &recording.boundary
        {
            let Some(duration) = point.and_then(|name| {
                recording
                    .duration
                    .get(&RecordedName(<&str>::from(name).into()))
            }) else {
                return Err(ReplayError::new(
                    "lending replay did not complete a component",
                ));
            };
            if owner.is_some() || *calls != 1 {
                return Err(ReplayError::new(format!(
                    "lending replay requires exactly one completed component, observed {calls}"
                )));
            }
            if recording.extent.first != *point || recording.extent.last != *point {
                return Err(ReplayError::new(
                    "the selected component must enclose every recorded point",
                ));
            }
            result.component_elapsed = Some(collector::Elapsed {
                wall: duration.wall,
                cpu: duration.cpu,
            });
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
    Observations::from_snapshot(snapshot)?
        .point_checks(capture, operation)
        .finish()
}

/// One-based position of a key in a reader's declared key inventory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KeySlot {
    /// Position in declaration order.
    ordinal: u64,
    /// Number of declared keys.
    count: u64,
}

impl KeySlot {
    /// Select a key by its one-based ordinal and the total number of keys.
    ///
    /// # Errors
    ///
    /// Rejects an ordinal outside `1..=count` or values too large for the counters.
    pub fn new(ordinal: usize, count: usize) -> Result<Self, ReplayError> {
        if !(1..=count).contains(&ordinal) {
            return Err(ReplayError::new(format!(
                "key ordinal {ordinal} outside 1..={count}"
            )));
        }
        Ok(Self {
            ordinal: u64::try_from(ordinal).map_err(|_overflow| ReplayProblem::InvalidCountSet)?,
            count: u64::try_from(count).map_err(|_overflow| ReplayProblem::InvalidCountSet)?,
        })
    }

    /// Require both inventory counters and no other counters on the keyed call.
    fn verify(self, name: &RecordedName, counts: &PointCounts) -> Result<(), ReplayError> {
        let expected = BTreeMap::from([
            (
                RecordedName("key_count".into()),
                ObservationAmount::from(self.count),
            ),
            (
                RecordedName("key_ordinal".into()),
                ObservationAmount::from(self.ordinal),
            ),
        ]);
        if counts.named != expected {
            return Err(ReplayError::new(format!(
                "{name} expected key_count={} key_ordinal={}, observed {:?}",
                self.count, self.ordinal, counts.named
            )));
        }
        Ok(())
    }
}

/// Check which injected recorder receives a provider point during a test.
#[derive(Debug)]
pub struct PointProbe {
    /// Full production point name.
    name: RecordedName,
    /// Recorder injected into the worker under test.
    worker: RecordingKit,
    /// Independent recorder injected into its storage.
    storage: RecordingKit,
}

impl PointProbe {
    /// Select the full point name expected on the worker.
    #[must_use]
    pub fn new(name: &'static str) -> Self {
        Self {
            name: RecordedName(name.into()),
            worker: RecordingKit::default(),
            storage: RecordingKit::default(),
        }
    }

    /// Share the worker recorder with the implementation under test.
    #[must_use]
    pub fn worker(&self) -> RecordingKit {
        self.worker.clone()
    }

    /// Share the independent storage recorder with the backing store.
    #[must_use]
    pub fn storage(&self) -> RecordingKit {
        self.storage.clone()
    }

    /// Start fresh recordings for one operation and return its output unchanged.
    /// Run successive checks on the same probe sequentially.
    ///
    /// # Errors
    ///
    /// Both recordings must be complete. The selected point must run once on
    /// the worker and never on storage. Other completed points are allowed.
    pub fn verify_once<T>(&self, operation: impl FnOnce() -> T) -> Result<T, ReplayError> {
        self.verify_calls(1, operation)
    }

    /// Run one operation and require its selected point on the worker exactly
    /// `expected` times, with no matching calls on storage.
    ///
    /// # Errors
    ///
    /// The count must be positive, both recordings must be complete and the
    /// selected point must match the required count and recorder.
    pub fn verify_calls<T>(
        &self,
        expected: u64,
        operation: impl FnOnce() -> T,
    ) -> Result<T, ReplayError> {
        if expected == 0 {
            return Err(ReplayError::new("the worker call count must be positive"));
        }
        self.verify(&self.name, expected, None, operation)
    }

    /// Check a single `.fill_key` dispatch using the probe for its paired `.fill`.
    /// Other completed operations are allowed. Run checks sequentially on a probe.
    ///
    /// # Errors
    ///
    /// Requires a whole-fill point name, complete recordings, a single keyed
    /// worker call with the expected counters, and no whole fill on either
    /// recorder or keyed fill on storage.
    pub fn verify_keyed_once<T>(
        &self,
        slot: KeySlot,
        operation: impl FnOnce() -> T,
    ) -> Result<T, ReplayError> {
        if !self.name.0.ends_with(".fill") {
            return Err(ReplayError::new(format!(
                "expected a .fill point, got {}",
                self.name
            )));
        }
        let keyed = RecordedName(format!("{}_key", self.name).into());
        self.verify(&keyed, 1, Some(slot), operation)
    }

    /// Start a fresh sample and check dispatch ownership after both recorders close.
    fn verify<T>(
        &self,
        name: &RecordedName,
        expected: u64,
        slot: Option<KeySlot>,
        operation: impl FnOnce() -> T,
    ) -> Result<T, ReplayError> {
        self.worker.begin_sample();
        self.storage.begin_sample();
        let output = operation();
        let observations = |kit: &RecordingKit, role: &str| {
            kit.observations()
                .map_err(|error| ReplayError::new(format!("{name} on {role}: {error}")))
        };
        let worker = observations(&self.worker, "worker")?;
        let storage = observations(&self.storage, "storage")?;
        let selected = worker.points.get(name);
        let calls = selected.map_or(0, |point| point.counts.calls.0);
        let stored = storage
            .points
            .get(name)
            .map_or(0, |point| point.counts.calls.0);
        let Some(point) = selected.filter(|_| calls == expected && stored == 0) else {
            return Err(ReplayError::new(format!(
                "{name} expected worker={expected} storage=0 calls, observed worker={calls} storage={stored}"
            )));
        };
        if let Some(slot) = slot {
            for (role, recording) in [("worker", &worker), ("storage", &storage)] {
                if recording.points.contains_key(&self.name) {
                    return Err(ReplayError::new(format!(
                        "{name} also recorded {} on {role}",
                        self.name
                    )));
                }
            }
            if storage.points.contains_key(name) {
                return Err(ReplayError::new(format!("{name} recorded on storage")));
            }
            slot.verify(name, &point.counts)?;
        }
        Ok(output)
    }
}
