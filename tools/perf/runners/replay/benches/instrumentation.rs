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
}

impl ReplayCase<RecordingKit> for SpanReplay {
    const OPERATION: OperationId = index_span::OFF_REPLAY;
    type Prepared = OffSample;
    type Expected = RecordingKit;
    type Output<'a> = ();

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<OffSample, RecordingKit>, ReplayError> {
        let span = index_span::restore(capture)?;
        IndexSpan::new(kit.clone()).dispatch(&span);
        kit.verify_points(capture, index_span::REFERENCE)?;
        Ok(Preparation {
            prepared: OffSample {
                workload: IndexSpan::new(Off),
                input: span,
            },
            expected: kit,
        })
    }
    fn run(state: &mut OffSample) {
        state.workload.dispatch(std::hint::black_box(&state.input));
    }
    fn verify<'a>(expected: &RecordingKit, (): (), checks: &mut ryo_replay::OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check("off-emitted-no-observations", expected.verify_quiet());
    }
}

fn main() -> Result<(), ReplayError> {
    let mut suite = ryo_replay::Suite::from_env(std::io::stdout())?;
    let case_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/instruments/django-index-build");
    suite.run::<SpanReplay>(Capture::manifest(&case_dir))?;
    suite.finish()
}
