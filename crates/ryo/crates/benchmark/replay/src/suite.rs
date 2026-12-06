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

impl RecordingKit {
    /// Compare recorded point names, calls and row totals with an independent capture expectation.
    ///
    /// # Errors
    ///
    /// Reports any omitted, additional or mismatched point.
    pub fn verify_points(
        &self,
        capture: &Capture,
        operation: super::OperationId,
    ) -> Result<(), ReplayError> {
        let observed = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        capture.check_points(
            operation.0,
            observed
                .points
                .iter()
                .map(|(&point, t)| (point, (t.calls, t.inputs, t.outputs)))
                .collect(),
        )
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
        Self::from_args(std::env::args().skip(1))
    }

    /// Parse replay options supplied by a package bench.
    ///
    /// # Errors
    ///
    /// Reports unknown options, missing values or an invalid sample count.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Result<Self, ReplayError> {
        let mut args = args.into_iter().filter(|s| s != "--bench");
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
            kit.verify_points(&capture, C::OPERATION)?;
            let observed = kit
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OperationId;

    struct VerifyCapture;

    impl ReplayCase<RecordingKit> for VerifyCapture {
        const OPERATION: OperationId = OperationId::new("reader.decode");
        type Prepared = ();
        type Expected = u64;
        type Output<'a> = u64;

        fn prepare(capture: &Capture, kit: RecordingKit) -> Result<((), u64), ReplayError> {
            let point = PointName::from("reader.item");
            let start = kit.enter(point);
            kit.leave(start, 2.into(), 1.into());
            kit.verify_points(capture, OperationId::new("reference.read"))?;
            assert!(capture.operation_count(OperationId::new("absent")).is_err());
            assert_eq!(capture.only_input()?, b"abc");
            assert_eq!(capture.file("input.txt")?, b"abc");
            Ok(((), capture.operation_count(Self::OPERATION)?))
        }

        fn run((): &mut ()) -> u64 {
            1
        }

        fn verify<'a>(expected: &u64, actual: u64) -> Result<(), ReplayError>
        where
            Self::Prepared: 'a,
        {
            if *expected == actual {
                Ok(())
            } else {
                Err(ReplayError::new("capture count differs"))
            }
        }
    }

    #[test]
    fn collection_resets_preparation_and_checks_the_declared_count() {
        let directory =
            std::env::temp_dir().join(format!("ryo-replay-suite-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("create test capture");
        let manifest = Capture::manifest(&directory);
        let source = r#"
corpus_revision = "1111111111111111111111111111111111111111"
engine_revision = "2222222222222222222222222222222222222222"
[[files]]
path = "input.txt"
roles = ["input", "expected"]
sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
[operations]
"reader.decode" = 1
[[points]]
operation = "reference.read"
point = "reader.item"
calls = 1
rows_in = 2
rows_out = 1
"#;
        std::fs::write(directory.join("input.txt"), b"abc").expect("write test input");
        std::fs::write(&manifest, source).expect("write test manifest");
        let mut suite = Suite {
            selected: None,
            samples: 1,
            matched: 0,
            list: false,
        };
        suite
            .run::<VerifyCapture>(manifest)
            .expect("collect one capture");
        suite.finish().expect("one matching case");
        std::fs::remove_dir_all(directory).expect("remove test capture");
        // The public parser must also return an actionable error for libtest's own switches.
        if let Err(error) = Suite::from_env() {
            assert!(error.to_string().contains("unknown replay option"));
        }
    }
}
