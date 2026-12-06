use super::{Capture, ReplayCase, ReplayError};
use cpu_time::ThreadTime;
use ryo_measure::{Instruments, OutcomeName, PointName, RowsIn, RowsOut};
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

/// Case selection and collection for one package bench target.
#[derive(Debug)]
pub struct Suite {
    selected: Option<String>,
    samples: usize,
    matched: usize,
    list: bool,
}

impl Suite {
    /// Accept --case NAME, --samples N or --list from Cargo's bench entry point.
    ///
    /// # Errors
    ///
    /// Reports unknown options, missing values or an invalid sample count.
    pub fn from_env() -> Result<Self, ReplayError> {
        let mut args = std::env::args().skip(1).filter(|s| s != "--bench");
        let mut suite = Self {
            selected: None,
            samples: 3,
            matched: 0,
            list: false,
        };
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--list" => suite.list = true,
                "--case" => {
                    suite.selected = Some(
                        args.next()
                            .ok_or_else(|| ReplayError::new("--case requires a name"))?,
                    );
                }
                "--samples" => {
                    suite.samples = args
                        .next()
                        .and_then(|n| n.parse().ok())
                        .filter(|&n| n > 0)
                        .ok_or_else(|| ReplayError::new("--samples requires a positive count"))?;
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
        let operation = C::OPERATION.0;
        if self.selected.as_ref().is_some_and(|s| s != operation) {
            return Ok(());
        }
        self.matched += 1;
        if self.list {
            println!("{operation}");
            return Ok(());
        }
        let capture = Capture::load(manifest.as_ref())?;
        for sample in 1..=self.samples {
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
            let observed = kit
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            capture.check_points(
                operation,
                observed
                    .points
                    .iter()
                    .map(|(&point, t)| (point, (t.calls, t.inputs, t.outputs)))
                    .collect(),
            )?;
            if let Some(count) = capture.operations.get(operation) {
                println!("OPERATIONS\t{operation}\tcount={count}");
            }
            println!(
                "REPLAY\t{operation}\tsample={sample}\tcapture={}\twall_ns={}\tthread_cpu_ns={}",
                capture.digest,
                wall.as_nanos(),
                cpu.as_nanos()
            );
            for (point, t) in &observed.points {
                println!(
                    "POINT\t{point}\tcalls={}\trows_in={}\trows_out={}\twall_ns={}\tthread_cpu_ns={}",
                    t.calls,
                    t.inputs,
                    t.outputs,
                    t.wall.as_nanos(),
                    t.cpu.as_nanos()
                );
            }
            for ((point, name), count) in &observed.outcomes {
                println!("OUTCOME\t{point}\t{name}\tcount={count}");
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
        if self.matched == 0 {
            Err(ReplayError::new("no replay cases matched"))
        } else {
            Ok(())
        }
    }
}
