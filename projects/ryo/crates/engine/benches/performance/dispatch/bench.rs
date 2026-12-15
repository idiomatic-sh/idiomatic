//! Individually selectable owner clocks for captured engine invocations.

use crate::Workers;
use crate::corpus::Branch;
use crate::corpus::check_ops;
use crate::suites::{cross_file, scan, screen};
use instrumentation::Off;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_table::table::interface::TableServicePort;
use ryo_tree::trees::interface::TreesServicePort;

/// Reuse the batch's full semantic oracle, charging only the selected production dispatch.
/// The recorder rejects a second call or a mismatched source, even when row counts agree.
macro_rules! single_dispatch {
    ($case:ident, $batch:path, $point:literal) => {
        single_dispatch!(
            $case,
            $batch,
            concat!("engine.", $point),
            $point,
            <$batch as ReplayCase<ComponentKit, Workers<ComponentKit,D,O,T,A>>>::prepare
        );
    };
    ($case:ident, $batch:path, $op:expr, $point:literal, $prepare:expr) => {
        #[doc = concat!("One production dispatch of ", $point, ".")]
        pub(crate) struct $case;
        impl $case {
            pub(crate) fn bind(
                kit: RecordingKit,
            ) -> Workers<
                ComponentKit,
                impl Words<Instruments = ComponentKit>,
                impl Words<Instruments = Off>,impl TreesServicePort,impl TableServicePort+'static,
            > {
                crate::workers(kit.at_point($point))
            }
        }
        impl<D: Words<Instruments = ComponentKit>, O: Words<Instruments = Off>,T:TreesServicePort,A:TableServicePort+'static>
            ReplayCase<RecordingKit, Workers<ComponentKit,D,O,T,A>> for $case
        {
            const OPERATION: OperationId = OperationId::new($op);
            type Prepared =
                <$batch as ReplayCase<ComponentKit, Workers<ComponentKit,D,O,T,A>>>::Prepared;
            type Expected =
                <$batch as ReplayCase<ComponentKit, Workers<ComponentKit,D,O,T,A>>>::Expected;
            type Output<'a> =
                <$batch as ReplayCase<ComponentKit, Workers<ComponentKit,D,O,T,A>>>::Output<'a>;

            fn prepare(
                capture: &Capture,
                kit: Workers<ComponentKit,D,O,T,A>,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                check_ops(
                    capture,
                    <Self as ReplayCase<RecordingKit, Workers<ComponentKit,D,O,T,A>>>::OPERATION,
                    1,
                )?;
                ($prepare)(capture, kit)
            }
            fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
                <$batch as ReplayCase<ComponentKit, Workers<ComponentKit,D,O,T,A>>>::run(state)
            }
            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                <$batch as ReplayCase<ComponentKit, Workers<ComponentKit,D,O,T,A>>>::verify(
                    expected, actual, checks,
                );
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
single_dispatch!(
    EvaluateFold,
    scan::ScanReplay,
    "engine.scan.evaluate-fold",
    "execute.rule.evaluate",
    scan::folded_case
);
single_dispatch!(
    LocateFold,
    scan::ScanReplay,
    "engine.scan.locate-fold",
    "execute.rule.locate",
    scan::folded_case
);
single_dispatch!(
    BudgetCheck,
    cross_file::CrossFileReplay<1>,
    "cross_file.budget.check"
);
single_dispatch!(
    NumberFiles,
    cross_file::CrossFileReplay<1>,
    "cross_file.joined.number"
);
single_dispatch!(
    LocateCandidates,
    cross_file::CrossFileReplay<1>,
    "cross_file.locate"
);
single_dispatch!(
    AdmitEvaluation,
    cross_file::CrossFileReplay<2>,
    "engine.cross_file.admit_evaluation",
    "ryo_engine::cross_file::concepts::repeats::service::admit_evaluation",
    <cross_file::CrossFileReplay<2> as ReplayCase<
        ComponentKit,
        Workers<ComponentKit, D, O, T, A>,
    >>::prepare
);
single_dispatch!(
    ProjectTable,
    cross_file::CrossFileReplay<2>,
    "engine.cross_file.materialize",
    "ryo_engine::cross_file::concepts::joined::service::materialize_project_table",
    <cross_file::CrossFileReplay<2> as ReplayCase<
        ComponentKit,
        Workers<ComponentKit, D, O, T, A>,
    >>::prepare
);
single_dispatch!(
    BindClauses,
    screen::ScreenReplay,
    "screen.prepare.bind_clauses"
);
single_dispatch!(
    CompactWitness,
    screen::ScreenReplay,
    "screen.prepare.compact"
);
single_dispatch!(
    CompilePattern,
    screen::ScreenReplay,
    "screen.prepare.pattern"
);
single_dispatch!(
    CaptureCatalog,
    scan::ScanReplay,
    "engine.scan.share.catalog",
    "execute.share.catalog",
    <scan::ScanReplay as ReplayCase<ComponentKit, Workers<ComponentKit, D, O, T, A>>>::prepare
);
single_dispatch!(
    UpfrontIndex,
    scan::ScanReplay,
    "engine.scan.share.upfront",
    "execute.share.upfront",
    <scan::ScanReplay as ReplayCase<ComponentKit, Workers<ComponentKit, D, O, T, A>>>::prepare
);
single_dispatch!(
    RegisterCrossings,
    scan::ScanReplay,
    "engine.scan.share.crossings",
    "execute.share.crossings",
    <scan::ScanReplay as ReplayCase<ComponentKit, Workers<ComponentKit, D, O, T, A>>>::prepare
);
single_dispatch!(
    GroupEntries,
    scan::ScanReplay,
    "engine.scan.scan.group_entries",
    "execute.scan.group_entries",
    |capture, kit| scan::branch_case(capture, kit, Branch::Match)
);
single_dispatch!(
    ResetFacts,
    scan::ScanReplay,
    "engine.scan.scan.reset_facts",
    "execute.scan.reset_facts",
    |capture, kit| scan::branch_case(capture, kit, Branch::Match)
);
single_dispatch!(
    ResolveDemand,
    scan::ScanReplay,
    "engine.scan.demand",
    "execute.scan.demand",
    |capture, kit| scan::branch_case(capture, kit, Branch::Match)
);
single_dispatch!(
    RecoveredGuards,
    screen::ScreenReplay,
    "engine.screen.checks.row_guards",
    "screen.checks.row_guards",
    |capture, kit| screen::branch_case(capture, kit, Branch::Recovered)
);
single_dispatch!(
    PublishFrontier,
    scan::ScanReplay,
    "engine.scan.rule.frontier",
    "execute.rule.frontier",
    |capture, kit| scan::branch_case(capture, kit, Branch::Match)
);
single_dispatch!(
    RuleCoverage,
    scan::ScanReplay<1>,
    "engine.scan.rule.coverage",
    "execute.rule.coverage",
    <scan::ScanReplay<1> as ReplayCase<ComponentKit, Workers<ComponentKit, D, O, T, A>>>::prepare
);
single_dispatch!(
    FillCatalog,
    scan::ScanReplay<1>,
    "engine.scan.facts.fill",
    "execute.facts.fill",
    <scan::ScanReplay<1> as ReplayCase<ComponentKit, Workers<ComponentKit, D, O, T, A>>>::prepare
);
single_dispatch!(
    FactWords,
    screen::ScreenReplay,
    "engine.screen.checks.fact_words",
    "screen.checks.fact_words",
    |capture, kit| screen::branch_case(capture, kit, Branch::Miss)
);
