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
        single_dispatch!(
            $case,
            $batch,
            concat!("engine.", $point),
            $point,
            <$batch as ReplayCase<ComponentKit>>::prepare
        );
    };
    ($case:ident, $batch:path, $op:expr, $point:literal, $prepare:expr) => {
        #[doc = concat!("One production dispatch of ", $point, ".")]
        pub(crate) struct $case;
        impl ReplayCase<RecordingKit> for $case {
            const OPERATION: OperationId = OperationId::new($op);
            type Prepared = <$batch as ReplayCase<ComponentKit>>::Prepared;
            type Expected = <$batch as ReplayCase<ComponentKit>>::Expected;
            type Output<'a> = <$batch as ReplayCase<ComponentKit>>::Output<'a>;

            fn prepare(
                capture: &Capture,
                kit: RecordingKit,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                check_ops(capture, Self::OPERATION, 1)?;
                ($prepare)(capture, kit.at_point($point))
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

/// Branch selected from the original capture before running the production service.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Branch {
    /// Whole file with a literal match.
    Match,
    /// Whole file with no literal match.
    Miss,
    /// Diagnostic forces both direct screen bindings to run.
    Recovered,
}

/// Rebase one original file to ordinal zero, preserving its syntax, bytes and links.
fn select_file(
    capture: &Capture,
    branch: Branch,
) -> Result<(String, crate::corpus::FixtureFile), ReplayError> {
    let fixture = crate::corpus::decode_capture(capture)?;
    for file in fixture.files {
        let rows = scan::expected_rows(&file, 0, fixture.present_word.as_bytes())?;
        let actual = if file.events.iter().any(|event| event.0 == 4) {
            Branch::Recovered
        } else if rows[1].is_empty() {
            Branch::Miss
        } else {
            Branch::Match
        };
        if actual == branch && !rows[0].is_empty() {
            return Ok((fixture.present_word, file));
        }
    }
    Err(ReplayError::new("capture lacks the selected file branch"))
}
single_dispatch!(
    ScreenContents,
    screen::ScreenReplay,
    "engine.screen.contents",
    "screen.screen.contents",
    |capture, kit| screen::branch_case(capture, kit, Branch::Match)
);
single_dispatch!(
    ScreenMatch,
    screen::ScreenReplay,
    "engine.screen.match",
    "screen.screen.checks",
    |capture, kit| screen::branch_case(capture, kit, Branch::Match)
);
single_dispatch!(
    ScreenMiss,
    screen::ScreenReplay,
    "engine.screen.miss",
    "screen.screen.checks",
    |capture, kit| screen::branch_case(capture, kit, Branch::Miss)
);
single_dispatch!(
    ScreenRecovery,
    screen::ScreenReplay,
    "engine.screen.recovered",
    "screen.screen.checks",
    |capture, kit| screen::branch_case(capture, kit, Branch::Recovered)
);
single_dispatch!(
    ScanMatch,
    scan::ScanReplay,
    "engine.scan.match",
    "execute.scan",
    |capture, kit| scan::branch_case(capture, kit, Branch::Match)
);
single_dispatch!(
    ScanMiss,
    scan::ScanReplay,
    "engine.scan.miss",
    "execute.scan",
    |capture, kit| scan::branch_case(capture, kit, Branch::Miss)
);
single_dispatch!(
    ScanRead,
    scan::ScanReplay,
    "engine.scan.read",
    "execute.scan.read_parse",
    |capture, kit| scan::branch_case(capture, kit, Branch::Match)
);
single_dispatch!(
    ScanCheck,
    scan::ScanReplay,
    "engine.scan.checks",
    "execute.scan.checks",
    |capture, kit| scan::branch_case(capture, kit, Branch::Miss)
);
single_dispatch!(
    ScanEvaluation,
    scan::ScanReplay,
    "engine.scan.evaluation",
    "execute.scan.evaluation",
    |capture, kit| scan::branch_case(capture, kit, Branch::Match)
);
single_dispatch!(
    ScanPublish,
    scan::ScanReplay,
    "engine.scan.publish",
    "execute.scan.publish",
    |capture, kit| scan::branch_case(capture, kit, Branch::Miss)
);
single_dispatch!(CompileRoots, screen::ScreenReplay, "screen.prepare.roots");
single_dispatch!(FinalizeProofs, screen::ScreenReplay, "screen.prepare.proof");
