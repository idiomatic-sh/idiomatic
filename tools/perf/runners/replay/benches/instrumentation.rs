//! Replay the production Off adapter with arguments observed during a Django table index build.
use instrumentation::Off;
use ryo_replay::{
    Capture, OperationId, Preparation, RecordingKit, ReplayCase, ReplayError,
    index_span::{self, CapturedIndexBuild, IndexSpan},
};

/// Time the shared Off implementation using the authentic Ryo span.
struct SpanReplay;

/// Workload and captured input restored before each timed sample.
struct OffSample {
    /// Production adapter selected for the timed operation.
    workload: IndexSpan<Off>,
    /// Verified input shared by the audit and the timed call.
    input: CapturedIndexBuild,
    /// Observe the actual dispatch independently of the expected silence.
    recorder: RecordingKit,
}

impl ReplayCase<RecordingKit> for SpanReplay {
    const OPERATION: OperationId = index_span::OFF_REPLAY;
    type Prepared = OffSample;
    type Expected = bool;
    type Output<'a> = &'a RecordingKit;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<OffSample, bool>, ReplayError> {
        let span = index_span::restore(capture)?;
        IndexSpan::new(kit.clone()).dispatch(&span);
        kit.verify_points(capture, index_span::REFERENCE)?;
        Ok(Preparation {
            prepared: OffSample {
                workload: IndexSpan::new(Off),
                input: span,
                recorder: kit,
            },
            expected: true,
        })
    }
    fn run(state: &mut OffSample) -> &RecordingKit {
        state.workload.dispatch(std::hint::black_box(&state.input));
        &state.recorder
    }
    fn verify<'a>(expected: &bool, actual: &'a RecordingKit, checks: &mut ryo_replay::OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let quiet = actual.verify_quiet();
        let verdict = if *expected {
            quiet
        } else if quiet.is_ok() {
            Err(ReplayError::new("expected an observation, got silence"))
        } else {
            Ok(())
        };
        checks.check("off-emitted-no-observations", verdict);
    }
}

fn main() -> Result<(), ReplayError> {
    let mut suite = ryo_replay::Suite::from_env(std::io::stdout())?;
    let case_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/instruments/django-index-build");
    suite.run::<SpanReplay>(Capture::manifest(&case_dir))?;
    suite.finish()
}
