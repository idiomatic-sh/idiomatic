//! Replay suite index for `ryo_engine`.

/// Cross-file replay and synthetic growth benchmark.
pub(crate) mod cross_file;
/// Per-file scan replay and synthetic growth benchmark.
pub(crate) mod scan;
/// Two-pass screen replay and synthetic growth benchmark.
pub(crate) mod screen;

use crate::corpus::check_ops;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Reuse the batch's full semantic oracle, charging only the selected production dispatch.
/// The recorder rejects a second call or a mismatched source, even when row counts agree.
macro_rules! single_dispatch {
    ($case:ident, $batch:path, $point:literal) => {
        #[doc = concat!("One production dispatch of ", $point, ".")]
        pub(crate) struct $case;
        impl ReplayCase<RecordingKit> for $case {
            const OPERATION: OperationId = OperationId::new(concat!("engine.", $point));
            type Prepared = <$batch as ReplayCase<ComponentKit>>::Prepared;
            type Expected = <$batch as ReplayCase<ComponentKit>>::Expected;
            type Output<'a> = <$batch as ReplayCase<ComponentKit>>::Output<'a>;

            fn prepare(
                capture: &Capture,
                kit: RecordingKit,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                check_ops(capture, Self::OPERATION, 1)?;
                <$batch as ReplayCase<ComponentKit>>::prepare(capture, kit.at_point($point))
            }
            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                <$batch as ReplayCase<ComponentKit>>::run(state)
            }
            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                <$batch as ReplayCase<ComponentKit>>::verify(expected, actual, checks);
            }
        }
    };
}
single_dispatch!(ScreenPlan, screen::ScreenReplay, "screen.prepare_screens");
single_dispatch!(ScreenOrder, screen::ScreenReplay, "screen.prepare.arrange");
single_dispatch!(OpenWorker, scan::ScanReplay, "execute.open");
single_dispatch!(
    JoinRequests,
    cross_file::CrossFileReplay,
    "cross_file.cross_file"
);
single_dispatch!(
    JoinHandovers,
    cross_file::CrossFileReplay,
    "cross_file.carry.join"
);
single_dispatch!(
    ProjectFiles,
    cross_file::CrossFileReplay,
    "cross_file.population.files"
);
single_dispatch!(
    LastReaders,
    cross_file::CrossFileReplay,
    "cross_file.last_reader.count"
);
single_dispatch!(SpreadJobs, cross_file::CrossFileReplay, "cross_file.spread");
single_dispatch!(
    FrameProgram,
    cross_file::CrossFileReplay,
    "cross_file.evaluate.frame"
);
