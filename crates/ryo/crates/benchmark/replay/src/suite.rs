//! Select workloads, measure their production path and verify independent answers.
use super::{
    artifacts::PointCounts, capture::Capture, case::ReplayCase, collector, error::ReplayError,
    operation::OperationId,
};
use ryo_measure::{Instruments, OutcomeName, PointName, RowsIn, RowsOut};
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

#[derive(Debug, Default)]
/// Inclusive observations accumulated at one named point.
struct Totals {
    /// Completed calls.
    calls: u64,
    /// Rows supplied across calls.
    inputs: u64,
    /// Rows produced across calls.
    outputs: u64,
    /// Total current-thread CPU duration.
    cpu: Duration,
    /// Total elapsed wall duration.
    wall: Duration,
}
#[derive(Debug, Default)]
/// Complete observation inventory for one replay sample.
struct Observed {
    /// Aggregated calls and rows per point.
    points: BTreeMap<&'static str, Totals>,
    /// Number of occurrences of each named outcome at its point.
    outcomes: BTreeMap<(&'static str, &'static str), u64>,
}

/// Point observer injected into the production component by the runner.
#[derive(Clone, Debug, Default)]
pub struct RecordingKit(Arc<Mutex<Observed>>);

impl Instruments for RecordingKit {
    type Start = collector::PointStart;
    fn enter(&self, point: PointName) -> Self::Start {
        let (wall, cpu) = collector::start();
        (point, wall, cpu)
    }
    fn leave(&self, start: Self::Start, rows_in: RowsIn, rows_out: RowsOut) {
        let (point, wall, cpu) = start;
        let elapsed = collector::elapsed((wall, cpu));
        let mut observed = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let total = observed.points.entry(point.into()).or_default();
        total.calls += 1;
        total.inputs += u64::from(rows_in);
        total.outputs += u64::from(rows_out);
        total.cpu += elapsed.cpu;
        total.wall += elapsed.wall;
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .outcomes
            .entry((point.into(), outcome.into()))
            .or_default() += 1;
    }
}

impl RecordingKit {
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
        capture.check_points(
            operation,
            &observed
                .points
                .iter()
                .map(|(&point, totals)| {
                    (
                        point,
                        PointCounts {
                            calls: totals.calls,
                            inputs: totals.inputs,
                            outputs: totals.outputs,
                        },
                    )
                })
                .collect(),
        )
    }
}

#[derive(Debug)]
/// Whether to list cases or measure their execution.
enum OutputMode {
    /// Print selected case names.
    List,
    /// Execute and verify selected cases.
    Sample,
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
    /// Optional case name requested on the command line.
    selected: Option<String>,
    /// Number of independently prepared samples for each case.
    samples: NonZeroUsize,
    /// Records whether the command matched a registered workload.
    selection: Selection,
    /// List or execute selected workloads.
    mode: OutputMode,
}

impl<W: Write> ReplaySuite<W> {
    /// Read Cargo's bench arguments and report to the supplied output.
    ///
    /// # Errors
    ///
    /// Reports invalid command-line options.
    pub fn from_env(output: W) -> Result<Self, ReplayError> {
        Self::from_args(std::env::args().skip(1), output)
    }

    /// Parse the given replay options and collect the report into the chosen output.
    ///
    /// # Errors
    ///
    /// Reports invalid command-line options.
    pub fn from_args(
        args: impl IntoIterator<Item = String>,
        output: W,
    ) -> Result<Self, ReplayError> {
        let mut args = args.into_iter().filter(|argument| argument != "--bench");
        let mut suite = Self {
            output,
            selected: None,
            samples: NonZeroUsize::MIN.saturating_add(2),
            selection: Selection::Unmatched,
            mode: OutputMode::Sample,
        };
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--list" => suite.mode = OutputMode::List,
                "--case" => {
                    suite.selected = Some(
                        args.next()
                            .ok_or_else(|| ReplayError::new("--case requires a name"))?,
                    );
                }
                "--samples" => {
                    let value = args
                        .next()
                        .ok_or_else(|| ReplayError::new("--samples requires a count"))?;
                    suite.samples = value.parse::<NonZeroUsize>().map_err(|error| {
                        ReplayError::new(format!("invalid sample count: {error}"))
                    })?;
                }
                _ => return Err(ReplayError::new(format!("unknown replay option {flag}"))),
            }
        }
        Ok(suite)
    }
    /// Restore, run and check every selected sample.
    ///
    /// # Errors
    ///
    /// Reports invalid captures, unexpected point observations and case verification errors.
    pub fn run<C>(&mut self, manifest: impl AsRef<Path>) -> Result<(), ReplayError>
    where
        C: ReplayCase<RecordingKit>,
    {
        let operation: &str = C::OPERATION.into();
        if self
            .selected
            .as_ref()
            .is_some_and(|selected| selected != operation)
        {
            return Ok(());
        }
        self.selection = Selection::Matched;
        if matches!(self.mode, OutputMode::List) {
            writeln!(self.output, "{operation}")?;
            return Ok(());
        }
        let capture = Capture::load(manifest.as_ref())?;
        for sample in 1..=self.samples.get() {
            let kit = RecordingKit::default();
            let (mut state, expected) = C::prepare(&capture, kit.clone())?;
            {
                *kit.0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Observed::default();
            }
            let start = collector::start();
            let actual = std::hint::black_box(C::run(&mut state));
            let elapsed = collector::elapsed(start);
            C::verify(&expected, actual)?;
            kit.verify_points(&capture, C::OPERATION)?;
            let observed = kit
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(count) = capture.declared_count(C::OPERATION) {
                writeln!(self.output, "OPERATIONS\t{operation}\tcount={count}")?;
            }
            writeln!(
                self.output,
                "REPLAY\t{operation}\tsample={sample}\tcapture={}\twall_ns={}\tthread_cpu_ns={}",
                capture.digest(),
                elapsed.wall.as_nanos(),
                elapsed.cpu.as_nanos()
            )?;
            for (point, totals) in &observed.points {
                writeln!(
                    self.output,
                    "POINT\t{point}\tcalls={}\trows_in={}\trows_out={}\twall_ns={}\tthread_cpu_ns={}",
                    totals.calls,
                    totals.inputs,
                    totals.outputs,
                    totals.wall.as_nanos(),
                    totals.cpu.as_nanos()
                )?;
            }
            for ((point, name), count) in &observed.outcomes {
                writeln!(self.output, "OUTCOME\t{point}\t{name}\tcount={count}")?;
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
            Err(ReplayError::new("no replay cases matched"))
        } else {
            Ok(())
        }
    }
}
