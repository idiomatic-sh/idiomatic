//! Replay the production Off adapter with arguments observed during a Django table index build.
use instrumentation::{Instruments, Off};
use ryo_replay::{
    Capture, OperationId, Preparation, RecordingKit, ReplayCase, ReplayError,
    index_span::{self, CapturedIndexBuild},
};

/// Time the shared Off implementation using the authentic Ryo span.
struct SpanReplay;

impl<I: Instruments> ReplayCase<I> for SpanReplay {
    const OPERATION: OperationId = index_span::OFF_REPLAY;
    type Prepared = CapturedIndexBuild;
    type Expected = ();
    type Output<'a> = ();

    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<CapturedIndexBuild, ()>, ReplayError> {
        let span = index_span::restore(capture)?;
        let audit = RecordingKit::default();
        index_span::dispatch(&span, &audit);
        audit.verify_points(capture, index_span::REFERENCE)?;
        Ok(Preparation {
            prepared: span,
            expected: (),
        })
    }
    fn run(state: &mut CapturedIndexBuild) {
        index_span::dispatch(std::hint::black_box(state), &Off);
    }
    fn verify<'a>((): &(), (): ()) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        Ok(())
    }
}

fn main() -> Result<(), ReplayError> {
    let mut suite = ryo_replay::Suite::from_env(std::io::stdout())?;
    let case_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/instruments/django-index-build");
    suite.run::<SpanReplay>(Capture::manifest(&case_dir))?;
    suite.finish()
}
