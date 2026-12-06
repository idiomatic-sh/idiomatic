use super::{capture::Capture, case::ReplayCase, error::ReplayError, operation::OperationId};
use cpu_time::ThreadTime;
use ryo_measure::{Instruments, OutcomeName, PointName, RowsIn, RowsOut};
use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Debug, Default)]
struct Totals {
    calls: u64,
    inputs: u64,
    outputs: u64,
    cpu: Duration,
    wall: Duration,
}
#[derive(Debug, Default)]
struct Observed {
    points: BTreeMap<&'static str, Totals>,
    outcomes: BTreeMap<(&'static str, &'static str), u64>,
}

/// Point observer injected into the production component by the runner.
#[derive(Clone, Debug, Default)]
pub struct RecordingKit(Arc<Mutex<Observed>>);

impl Instruments for RecordingKit {
    type Start = (PointName, Instant, ThreadTime);
    fn enter(&self, point: PointName) -> Self::Start {
        (point, Instant::now(), ThreadTime::now())
    }
    fn leave(&self, (point, wall, cpu): Self::Start, inputs: RowsIn, outputs: RowsOut) {
        let elapsed = wall.elapsed();
        let cpu = cpu.elapsed();
        let mut observed = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let total = observed.points.entry(point.into()).or_default();
        total.calls += 1;
        total.inputs += u64::from(inputs);
        total.outputs += u64::from(outputs);
        total.cpu += cpu;
        total.wall += elapsed;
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
            operation.into(),
            observed
                .points
                .iter()
                .map(|(&point, t)| (point, (t.calls, t.inputs, t.outputs)))
                .collect(),
        )
    }
}

#[derive(Debug)]
enum OutputMode {
    List,
    Sample,
}

#[derive(Debug)]
enum Selection {
    Unmatched,
    Matched,
}

/// Case selection and collection for one package bench target.
#[derive(Debug)]
pub struct ReplaySuite<W = io::Stdout> {
    output: W,
    selected: Option<String>,
    samples: NonZeroUsize,
    selection: Selection,
    mode: OutputMode,
}

impl ReplaySuite {
    /// Accept --case NAME, --samples N or --list from Cargo's bench entry point.
    ///
    /// # Errors
    ///
    /// Reports unknown options, missing values or an invalid sample count.
    pub fn from_env() -> Result<Self, ReplayError> {
        Self::from_args(std::env::args().skip(1))
    }

    /// Parse replay options supplied by a package bench.
    ///
    /// # Errors
    ///
    /// Reports unknown options, missing values or an invalid sample count.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Result<Self, ReplayError> {
        Self::with_output(args, io::stdout())
    }
}

impl<W: Write> ReplaySuite<W> {
    /// Collect the report into the destination selected by the caller.
    ///
    /// # Errors
    ///
    /// Reports invalid command-line options.
    pub fn with_output(
        args: impl IntoIterator<Item = String>,
        output: W,
    ) -> Result<Self, ReplayError> {
        let mut args = args.into_iter().filter(|s| s != "--bench");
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
        if self.selected.as_ref().is_some_and(|s| s != operation) {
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
            let cpu = ThreadTime::now();
            let wall = Instant::now();
            let actual = std::hint::black_box(C::run(&mut state));
            let wall = wall.elapsed();
            let cpu = cpu.elapsed();
            C::verify(&expected, actual)?;
            kit.verify_points(&capture, C::OPERATION)?;
            let observed = kit
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(count) = capture.operations.get(operation) {
                writeln!(self.output, "OPERATIONS\t{operation}\tcount={count}")?;
            }
            writeln!(
                self.output,
                "REPLAY\t{operation}\tsample={sample}\tcapture={}\twall_ns={}\tthread_cpu_ns={}",
                capture.digest,
                wall.as_nanos(),
                cpu.as_nanos()
            )?;
            for (point, t) in &observed.points {
                writeln!(
                    self.output,
                    "POINT\t{point}\tcalls={}\trows_in={}\trows_out={}\twall_ns={}\tthread_cpu_ns={}",
                    t.calls,
                    t.inputs,
                    t.outputs,
                    t.wall.as_nanos(),
                    t.cpu.as_nanos()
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
