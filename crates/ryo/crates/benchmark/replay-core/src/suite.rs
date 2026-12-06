//! Select workloads, measure their production path and verify independent answers.
use super::{
    artifacts::{Calls, PointCounts, RecordedName},
    capture::Capture,
    case::{Preparation, ReplayCase},
    collector,
    error::{ReplayError, ReplayProblem},
    operation::OperationId,
};
use crate::arguments::{self, OutputMode, ReplayOptions};
use crate::artifacts::{CapturedInputRows, CapturedOutputRows};
use std::io::{self, Write};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Debug, Default)]
/// Inclusive observations accumulated at one named point.
struct Totals {
    /// Completed calls, input rows and output rows.
    counts: PointCounts,
    /// Total current-thread CPU duration.
    cpu: Duration,
    /// Total elapsed wall duration.
    wall: Duration,
}
#[derive(Debug, Default)]
/// Complete observation inventory for one replay sample.
struct Observed {
    /// Aggregated calls and rows per point.
    points: BTreeMap<RecordedName, Totals>,
    /// Number of occurrences of each named outcome at its point.
    outcomes: BTreeMap<NamedOutcome, Calls>,
}

/// A named result at one instrumented point.
#[derive(Debug, Eq, PartialEq, Ord, PartialOrd)]
struct NamedOutcome {
    /// Instrumented point that emitted the result.
    point: RecordedName,
    /// Name of the result observed at that point.
    outcome: RecordedName,
}

/// Point observer injected into the production component by the runner.
#[derive(Clone, Debug, Default)]
pub struct ReplayObservations(Arc<Mutex<Observed>>);

/// Static label read by point or outcome instrumentation.
#[derive(Clone, Copy, Debug)]
pub struct ObservationLabel(&'static str);

impl From<&'static str> for ObservationLabel {
    fn from(value: &'static str) -> Self {
        Self(value)
    }
}

/// Start recorded by the observer for one measured point.
#[derive(Clone, Copy, Debug)]
pub struct ObservationStart {
    /// Label kept until the point exits.
    point: ObservationLabel,
    /// The actual monotonic wall and thread clocks.
    clock: collector::SampleClock,
}

impl ReplayObservations {
    /// Start an observed point on the current thread.
    #[must_use = "pass this start to leave when the operation completes"]
    pub fn enter(&self, point: ObservationLabel) -> ObservationStart {
        ObservationStart {
            point,
            clock: collector::start(),
        }
    }
    /// Accumulate one finished call, its measured durations, and its logical row counts.
    pub fn leave(
        &self,
        start: ObservationStart,
        rows_in: CapturedInputRows,
        rows_out: CapturedOutputRows,
    ) {
        let elapsed = collector::elapsed(&start.clock);
        let mut observed = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let total = observed
            .points
            .entry(RecordedName(start.point.0.into()))
            .or_default();
        total.counts.calls.0 += 1;
        total.counts.inputs = (u64::from(total.counts.inputs) + u64::from(rows_in)).into();
        total.counts.outputs = (u64::from(total.counts.outputs) + u64::from(rows_out)).into();
        total.cpu += elapsed.cpu;
        total.wall += elapsed.wall;
    }
    /// Accumulate one named result at this point.
    pub fn outcome(&self, point: ObservationLabel, outcome: ObservationLabel) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .outcomes
            .entry(NamedOutcome {
                point: RecordedName(point.0.into()),
                outcome: RecordedName(outcome.0.into()),
            })
            .or_default()
            .0 += 1;
    }

    /// Compare recorded point names, calls and row totals with an independent capture expectation.
    ///
    /// # Errors
    ///
    /// Reports any omitted, additional or mismatched point.
    pub fn verify_points(
        &self,
        capture: &Capture,
        operation: OperationId,
    ) -> Result<(), ReplayError> {
        let observed = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        capture.reference().check_points(
            operation,
            &observed
                .points
                .iter()
                .map(|(point, totals)| (point, totals.counts))
                .collect(),
        )
    }
}

#[derive(Debug)]
/// Whether any registered case matched the requested selection.
enum Selection {
    /// No matching case encountered yet.
    Unmatched,
    /// At least one matching case was encountered.
    Matched,
}

/// Case selection and collection for one package bench target.
#[derive(Debug)]
pub struct ReplaySuite<W = io::Stdout> {
    /// Destination of list entries and completed samples.
    output: W,
    /// Decoded command-line selection and sampling options.
    options: ReplayOptions,
    /// Records whether the command matched a registered workload.
    selection: Selection,
}

impl<W: Write> ReplaySuite<W> {
    /// Read Cargo's bench arguments and report to the supplied output.
    ///
    /// # Errors
    ///
    /// Reports invalid command-line options.
    pub fn from_env(output: W) -> Result<Self, ReplayError> {
        Self::from_args(std::env::args_os().skip(1), output)
    }

    /// Parse the given replay options and collect the report into the chosen output.
    ///
    /// # Errors
    ///
    /// Reports invalid command-line options.
    pub fn from_args(
        args: impl IntoIterator<Item = impl Into<std::ffi::OsString>>,
        output: W,
    ) -> Result<Self, ReplayError> {
        Ok(Self {
            output,
            options: arguments::parse_os(args)?,
            selection: Selection::Unmatched,
        })
    }
    /// Restore, run and check every selected sample.
    ///
    /// # Errors
    ///
    /// Reports invalid captures, unexpected point observations and case verification errors.
    pub fn run<C, I>(
        &mut self,
        manifest: impl AsRef<Path>,
        bind: impl Fn(ReplayObservations) -> I,
    ) -> Result<(), ReplayError>
    where
        C: ReplayCase<I>,
    {
        let operation: &str = C::OPERATION.into();
        if self
            .options
            .selected
            .as_ref()
            .is_some_and(|selected| selected != operation)
        {
            return Ok(());
        }
        self.selection = Selection::Matched;
        if matches!(self.options.mode, OutputMode::List) {
            writeln!(self.output, "{operation}")?;
            return Ok(());
        }
        let capture = Capture::load(manifest.as_ref())?;
        for sample in 1..=self.options.samples.get() {
            let kit = ReplayObservations::default();
            let Preparation {
                mut prepared,
                expected,
            } = C::prepare(&capture, bind(kit.clone()))?;
            {
                *kit.0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Observed::default();
            }
            let start = collector::start();
            let actual = std::hint::black_box(C::run(&mut prepared));
            let elapsed = collector::elapsed(&start);
            C::verify(&expected, actual)?;
            kit.verify_points(&capture, C::OPERATION)?;
            let observed = kit
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(count) = capture.reference().declared_count(C::OPERATION) {
                writeln!(self.output, "OPERATIONS\t{operation}\tcount={count}")?;
            }
            writeln!(
                self.output,
                "REPLAY\t{operation}\tsample={sample}\tcapture={}\twall_ns={}\tthread_cpu_ns={}",
                capture.reference().digest,
                elapsed.wall.as_nanos(),
                elapsed.cpu.as_nanos()
            )?;
            for (point, totals) in &observed.points {
                writeln!(
                    self.output,
                    "POINT\t{point}\tcalls={}\trows_in={}\trows_out={}\twall_ns={}\tthread_cpu_ns={}",
                    totals.counts.calls,
                    u64::from(totals.counts.inputs),
                    u64::from(totals.counts.outputs),
                    totals.wall.as_nanos(),
                    totals.cpu.as_nanos()
                )?;
            }
            for (NamedOutcome { point, outcome }, count) in &observed.outcomes {
                writeln!(self.output, "OUTCOME\t{point}\t{outcome}\tcount={count}")?;
            }
        }
        Ok(())
    }
    /// Reject a typo or an empty package suite.
    ///
    /// # Errors
    ///
    /// Reports that the selection matched no registered operation.
    pub fn finish(self) -> Result<(), ReplayError> {
        if matches!(self.selection, Selection::Unmatched) {
            Err(ReplayProblem::NoCases.into())
        } else {
            Ok(())
        }
    }
}
