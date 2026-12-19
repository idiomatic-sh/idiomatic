//! Run the authenticated single-file operator workloads.
use divan::Divan;
use instrumentation::{Instruments, Off};
use ordered_study::Study;
use ryo_operators::operator_catalog::collections::operators::project::types::ProjectWriter;
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::run::concepts::{native_tables, row_groups, writers};
use ryo_operators::scalar_selection;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::write_policy::factory as writes;
use ryo_operators::{
    operator_catalog::types::OperatorName, snapshot::interface::SnapshotServicePort,
};
use ryo_replay::{Capture, ComponentKit, OperationId, RecordingKit, ReplayError, Suite};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::io;
use std::io::{Error as IoError, Result as IoResult, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use suites::active_kernel::{self, ActiveKernelReplay};
use suites::compare::CompareReplay;
use suites::file_run::{
    KindBucketReplay, KindReplay, NativeAxisReplay, ProjectReplay, RowGroupsReplay,
};
use suites::frame_owner::{self, OutputReplay, WorkerFrameReplay, WorkerWriteReplay};
use suites::kernel_prepare::{self, ReplacementReplay};
use suites::kernels::{
    AntijoinReplay, AxisReplay, AxisWalk, BandReplay, CaptureReplay, FirstRows, Install,
    IsolatedReplay, OpenCandidates, Pair, PhysicalOperation, Projection, PushedPair, ResolveInput,
    SelectionPair, SelectionScan, SortedBand,
};
use suites::kernels::{NestedPolicies, OrderedPolicies};
use suites::operator_catalog::{BindingsReplay, CatalogReplay, ScanIntervals, SourceIntervals};
use suites::prefix::{HitReplay, PrefixMatchReplay, PrefixReplay, PrefixTarget, StagesReplay};
use suites::prepare::{
    BandPolicies, BindingReplay, Candidates, CaptureLogicalReplay, DemandReplay, Expressions,
    Graph, Multiplicity, Partitions, PrepareReplay, Project, Selection, SelectionPlanReplay,
    StopMetadata,
};
use suites::run::{BoundItemReplay, NestedAnti, Probe, Restrict, RestrictedRunReplay, UnionReplay};
use suites::run_driver::{
    self, AsOfPolicy, DifferencePolicy, DirectKernel, Lookup, OrderedMatchPolicy, PartitionReplay,
    RunDriverReplay, Vacancy,
};
use suites::scalar_selection::SelectReplay;
use suites::snapshot::{HistoricalWorkerReplay, PlacesReplay, SnapshotReplay};
use suites::stops::FileGateReplay;
use suites::stops::{StopBindingReplay, StopsReplay};
use suites::worker::{GatherPolicy, RenderPolicy, WorkerReplay};
use suites::write_policy::WorkerWordsReplay;
use suites::{compare, fact_selection, kernels, operator_catalog, prepare, run, stops};
use tables::Store;
#[path = "../tests/support/file_loans/factory.rs"]
mod file_loans;
#[path = "../tests/support/function_file/factory.rs"]
mod function_file;
#[path = "../tests/support/kernel/factory.rs"]
mod kernel_fixture;
#[path = "../tests/support/projection/recorder.rs"]
mod projection;
#[path = "../tests/support/run/factory.rs"]
mod run_factory;
#[path = "../tests/support/tables/fake.rs"]
mod tables;
#[path = "../tests/support/operations/factory.rs"]
mod test_operations;

/// Construct replay fixtures and verify the independent oracles.
mod fixtures;
/// Current implementation of the optional paired graph study.
#[path = "archive/sources/ordered-current.rs.in"]
mod ordered_current;
/// The same workload and oracle compiled into the archived and current binaries.
#[path = "archive/sources/ordered-study.rs.in"]
mod ordered_study;
/// Isolated benchmark and replay suites per concept.
mod suites;

/// Replay file binding and admission separately over the same restored projection.
fn stop_replays(suite: &mut Suite, run_dir: &Path) -> Result<(), ReplayError> {
    stop_replay::<true>(suite, run_dir)?;
    stop_replay::<false>(suite, run_dir)
}
/// Select the worker construction or file binding point for all saved repositories.
fn stop_replay<const POLICY: bool>(suite: &mut Suite, run_dir: &Path) -> Result<(), ReplayError> {
    suite.run_corpus_matrix_with::<StopBindingReplay<POLICY>, _>(run_dir, |kit| {
        let recorder = kit.at_point(if POLICY {
            "operators.stop.policy"
        } else {
            "operators.stop.bind"
        });
        let (kit, words) = fixtures::bind_words(kit);
        let tree = run_factory::empty_tree();
        let selected = (
            ryo_operators::stops::concepts::decision::factory::new(
                run_factory::evaluation(
                    scalar_selection::factory::new(recorder.clone()),
                    &recorder,
                ),
                ryo_operators::stops::concepts::sets::factory::new(recorder.clone()),
                recorder.clone(),
            ),
            run_factory::prefix(recorder.clone(), &tree),
        );
        let frame =
            ryo_operators::frame_owner::factory::new(Store::default(), kit.clone(), writes::new);
        let policy = move || {
            ryo_operators::stops::factory::new::<_, Store, _, _>(selected.0, selected.1, &recorder)
        };
        (
            kit,
            words,
            (tree, fixtures::services::<RecordingKit, _, _>),
            (policy, frame),
        )
    })?;
    Ok(())
}

/// Project the captured kind index with the worker's physical table policy.
fn bucket_replay(suite: &mut Suite, manifest: &Path) -> Result<(), ReplayError> {
    suite.run_with::<KindBucketReplay, _>(manifest, |kit| {
        let frame =
            ryo_operators::frame_owner::factory::new(Store::default(), kit.clone(), writes::new);
        let tables = native_tables::factory::new(Off, writers::factory::new(Off));
        let words = fixtures::bind_words(kit);
        fixtures::bind_scan(run_factory::empty_tree(), words, (tables, frame))
    })?;
    Ok(())
}

/// The historical paths are all distinct, so all sixteen reach the dictionary.
struct GroupLookups;
impl PhysicalOperation<CaptureReplay> for GroupLookups {
    const ISOLATED: OperationId = OperationId::new("capture.match-groups");
    const CALLS: u64 = 16;
    const POINT: Option<&'static str> = Some(run_driver::GROUPS);
}
/// Inclusive lookup time includes traversal. The walk replay selects only the
/// inner span on a separate run, so the two measurements must not be added.
struct DictionaryLookup;
impl PhysicalOperation<CaptureReplay> for DictionaryLookup {
    const ISOLATED: OperationId = OperationId::new("capture.lookup");
    const CALLS: u64 = 16;
    const POINT: Option<&'static str> = Some(run_driver::LOOKUP);
}
/// The capture fixture has 16 distinct valid paths. Each takes one top-level walk.
struct SplitPaths;
impl PhysicalOperation<CaptureReplay> for SplitPaths {
    const ISOLATED: OperationId = OperationId::new("capture.walk");
    const CALLS: u64 = 16;
    const POINT: Option<&'static str> = Some(run_driver::WALK);
}
/// Register item and service measurements against the same independent answers.
fn capture_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    let paths = Capture::manifest(&directory.join("capture"));
    let spans = Capture::manifest(&directory.join("source-matches"));
    let bind = |kit| {
        let words = fixtures::bind_words(kit);
        fixtures::bind_scan(run_factory::empty_tree(), words, run_driver::capture_worker)
    };
    suite.run_with::<IsolatedReplay<CaptureReplay, GroupLookups>, _>(&paths, bind)?;
    suite.run_with::<IsolatedReplay<CaptureReplay, DictionaryLookup>, _>(&paths, bind)?;
    suite.run_with::<IsolatedReplay<CaptureReplay, SplitPaths>, _>(&paths, bind)?;
    suite.run_with::<HistoricalWorkerReplay<ScanIntervals>, _>(&spans, bind)?;
    suite.run_with::<HistoricalWorkerReplay<SourceIntervals>, _>(&spans, bind)
}
/// Restore and check the measured service and hot-operator boundaries.
fn replay() -> Result<(), ReplayError> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let run_dir = manifest_dir.join("tests/fixtures/run");
    let kernels_dir = manifest_dir.join("tests/fixtures/kernels");
    let mut suite = Suite::from_env(io::stdout())?;
    function_file::register(&mut suite)?;
    let scalar_manifest = Capture::manifest(&manifest_dir.join("tests/fixtures/compare/affix"));
    run::historical_worker_replays(&mut suite, &kernels_dir)?;
    fact_selection::fact_replay(&mut suite, &kernels_dir)?;
    capture_replays(&mut suite, &kernels_dir)?;
    paired_policies(&mut suite, &kernels_dir)?;
    let bind_scan = |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            fixtures::services::<ComponentKit, _, _>,
        )
    };
    let bind_worker = |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            fixtures::services::<RecordingKit, _, _>,
        )
    };
    suite.run_corpus_matrix_with::<RestrictedRunReplay, _>(&run_dir, bind_scan)?;
    syntax_replays(&mut suite, &kernels_dir)?;
    let native_kind = Capture::manifest(&kernels_dir.join("native-kind"));
    bucket_replay(&mut suite, &native_kind)?;
    suite.run_with::<KindReplay<false>, _>(&native_kind, bind_scan)?;
    suite.run_with::<KindReplay<true>, _>(&native_kind, bind_scan)?;
    suite.run_with::<PlacesReplay, _>(
        &Capture::manifest(&kernels_dir.join("native-places")),
        bind_scan,
    )?;
    suites::scalar_selection::register(&mut suite, &manifest_dir.join("tests/fixtures/compare"))?;
    compare::register(&mut suite, &manifest_dir.join("tests/fixtures/compare"))?;
    suite.run_with::<FileGateReplay, _>(&scalar_manifest, |kit| {
        let (kit, words) = fixtures::bind_words(kit);
        (
            ryo_operators::compare::factory::new(
                run_factory::evaluation(scalar_selection::factory::new(Off), &Off),
                Off,
            ),
            words,
            kit,
        )
    })?;
    suite.run_with::<CompareReplay, _>(&scalar_manifest, |kit| {
        ryo_operators::compare::factory::new(
            run_factory::evaluation(scalar_selection::factory::new(kit.clone()), &kit),
            kit,
        )
    })?;
    suite.run_corpus_matrix_with::<CatalogReplay, _>(&run_dir, run_factory::operator_catalog)?;
    suite.run_corpus_matrix_with::<BindingsReplay, _>(&run_dir, |kit| {
        operator_bindings::factory::new(kit.at_point(
            "ryo_operators::operator_catalog::concepts::operator_bindings::service::shape_of",
        ))
    })?;
    suite.run_corpus_matrix_with::<ReplacementReplay, _>(&run_dir, |kit| {
        let router_kit = kit.clone();
        let (kit, words) = fixtures::bind_words(kit);
        let kernels = run_factory::kernels(words, kit);
        ryo_operators::kernel_prepare::factory::new::<Store, _, _>(
            kernels.clone(),
            OperatorName::Project,
            DirectKernel(kernels, Off),
            router_kit,
        )
    })?;
    preparation_replays(&mut suite, &run_dir)?;
    suite.run_corpus_matrix_with::<BindingReplay<Graph>, _>(&run_dir, bind_scan)?;
    suite.run_corpus_matrix_with::<BindingReplay<Project>, _>(&run_dir, bind_scan)?;
    stop_replays(&mut suite, &run_dir)?;
    suite.run_corpus_matrix_with::<StopsReplay, _>(&run_dir, bind_scan)?;
    suite.run_corpus_matrix_with::<ProjectReplay, _>(&run_dir, bind_worker)?;
    suite.run_corpus_matrix_with::<ActiveKernelReplay, _>(&run_dir, bind_scan)?;
    suite.run_corpus_matrix_with::<RunDriverReplay, _>(&run_dir, bind_scan)?;
    suite
        .run_corpus_matrix_with::<IsolatedReplay<ProjectReplay, Install>, _>(&run_dir, bind_scan)?;
    suite.run_corpus_matrix_with::<IsolatedReplay<ProjectReplay, ResolveInput>, _>(
        &run_dir, bind_scan,
    )?;
    suite.run_corpus_matrix_with::<IsolatedReplay<ProjectReplay, FirstRows>, _>(
        &run_dir, bind_scan,
    )?;
    suite.run_corpus_matrix_with::<RowGroupsReplay, _>(&run_dir, |kit| {
        (kit, row_groups::factory::new(Off, ProjectWriter::default()))
    })?;
    transfer_replays(&mut suite, &run_dir)?;
    suite.run_corpus_matrix_with::<BoundItemReplay<true>, _>(&run_dir, bind_scan)?;
    suite.run_corpus_matrix_with::<BoundItemReplay<false>, _>(&run_dir, bind_scan)?;
    selection_replays(&mut suite, &kernels_dir)?;
    suite.finish()
}

/// Measure each selection and physical operator against its recorded fixture.
fn selection_replays(suite: &mut Suite, kernels_dir: &Path) -> Result<(), ReplayError> {
    let bind_scan = |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            fixtures::services::<ComponentKit, _, _>,
        )
    };
    let bind_worker = |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            active_kernel::workflow,
        )
    };
    let partition = Capture::manifest(&kernels_dir.join("heavy-partition"));
    suite.run_with::<PartitionReplay<Probe>, _>(&partition, bind_scan)?;
    suite.run_with::<PartitionReplay<Lookup>, _>(&partition, bind_scan)?;
    suite.run_with::<PartitionReplay<Vacancy>, _>(&partition, bind_scan)?;
    suite.run_with::<PartitionReplay<Restrict>, _>(&partition, bind_scan)?;
    suite.run_with::<PartitionReplay<NestedAnti>, _>(
        &Capture::manifest(&kernels_dir.join("nested-antijoin")),
        bind_scan,
    )?;
    let policies = |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            active_kernel::policy_services,
        )
    };
    suite.run_with::<NativeAxisReplay, _>(
        &Capture::manifest(&kernels_dir.join("native-kind")),
        policies,
    )?;
    suite.run_with::<PartitionReplay<OrderedPolicies>, _>(&partition, policies)?;
    suite.run_with::<PartitionReplay<NestedPolicies>, _>(
        &Capture::manifest(&kernels_dir.join("nested-antijoin")),
        policies,
    )?;
    let select = Capture::manifest(&kernels_dir.join("select"));
    suite.run_with::<SelectReplay, _>(&select, bind_worker)?;
    suite.run_with::<IsolatedReplay<SelectReplay, PushedPair>, _>(&select, bind_scan)?;
    suite.run_with::<IsolatedReplay<SelectReplay, OpenCandidates>, _>(&select, bind_scan)?;
    let with_snapshots = |kit| (bind_scan(kit), |observer| plan_snapshots(observer));
    suite.run_with::<SelectionPlanReplay<StopMetadata>, _>(&select, with_snapshots)?;
    suite.run_with::<SelectionPlanReplay<Partitions>, _>(&select, with_snapshots)?;
    let band = Capture::manifest(&kernels_dir.join("band"));
    suite.run_with::<BindingReplay<BandPolicies>, _>(&band, policies)?;
    suite.run_with::<BindingReplay<Expressions>, _>(&band, bind_scan)?;
    suite.run_with::<BindingReplay<Selection>, _>(&band, bind_scan)?;
    suite.run_with::<BindingReplay<Multiplicity>, _>(&band, bind_scan)?;
    suite.run_with::<BindingReplay<Candidates>, _>(&band, bind_scan)?;
    suite.run_with::<BandReplay, _>(&Capture::manifest(&kernels_dir.join("band")), bind_worker)?;
    suite.run_with::<AxisReplay, _>(&Capture::manifest(&kernels_dir.join("axis")), bind_worker)?;
    suite.run_with::<AntijoinReplay, _>(
        &Capture::manifest(&kernels_dir.join("antijoin")),
        bind_worker,
    )?;
    suite.run_with::<CaptureReplay, _>(
        &Capture::manifest(&kernels_dir.join("capture")),
        bind_worker,
    )?;
    suite.run_with::<IsolatedReplay<BandReplay>, _>(
        &Capture::manifest(&kernels_dir.join("band")),
        bind_scan,
    )?;
    suite.run_with::<IsolatedReplay<AxisReplay>, _>(
        &Capture::manifest(&kernels_dir.join("axis")),
        bind_scan,
    )?;
    suite.run_with::<IsolatedReplay<CaptureReplay>, _>(
        &Capture::manifest(&kernels_dir.join("capture")),
        bind_scan,
    )?;
    suite.run_with::<IsolatedReplay<AntijoinReplay>, _>(
        &Capture::manifest(&kernels_dir.join("antijoin")),
        bind_scan,
    )?;
    suite.run_with::<IsolatedReplay<AxisReplay, AxisWalk>, _>(
        &Capture::manifest(&kernels_dir.join("axis")),
        bind_scan,
    )?;
    suite.run_with::<IsolatedReplay<BandReplay, SortedBand>, _>(&band, bind_scan)?;
    suite.run_with::<IsolatedReplay<BandReplay, Pair>, _>(
        &Capture::manifest(&kernels_dir.join("band")),
        bind_scan,
    )?;
    suite.run_with::<IsolatedReplay<BandReplay, SelectionScan>, _>(&band, bind_scan)?;
    suite.run_with::<IsolatedReplay<BandReplay, SelectionPair>, _>(&band, bind_scan)?;
    suite.run_with::<IsolatedReplay<BandReplay, Projection>, _>(&band, bind_scan)?;
    Ok(())
}
/// Rows in the first growth input; the second contains four times as many.
const SIZE: u32 = 256;
/// Register each public service workload at both input sizes.
macro_rules! benchmarks {
    ($($suite:ident::$name:ident),+ $(,)?) => {
        const SERVICE_SUBJECTS:&[&str]=&[$(stringify!($name)),+];
        $(
        #[divan::bench(args=[SIZE,SIZE*4])]
        fn $name(bencher:divan::Bencher<'_,'_>,size:u32){ $suite::$name(bencher,size); }
        )+
    }
}
benchmarks!(
    compare::compare_new,
    compare::compare_bind,
    compare::compare_bind_globs,
    compare::compare_holds,
    prepare::prepare_new,
    prepare::kernels_new,
    kernel_prepare::plan_candidates,
    prepare::kernels_with,
    prepare::swapped_with,
    prepare::prepare_program,
    prepare::kernel_prepare,
    operator_catalog::catalog_new,
    operator_catalog::catalog_operators,
    operator_catalog::catalog_word,
    operator_catalog::catalog_find,
    operator_catalog::catalog_name,
    operator_catalog::catalog_inputs,
    operator_catalog::catalog_shape,
    run::run_new,
    stops::stops_new,
    stops::stops_empty,
    stops::stops_proceed,
    run::run_project,
    run::run_as_of_excluding,
    frame_owner::worker_write_answers,
);
/// Collect all required native Divan observations and verify their roster.
fn growth(count: u32) -> IoResult<()> {
    let table = Command::new(std::env::current_exe()?)
        .arg("--divan-samples")
        .arg(count.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !table.status.success() {
        return Err(IoError::other(format!("Divan exited {}", table.status)));
    }
    let rows = String::from_utf8(table.stdout).map_err(IoError::other)?;
    let mut out = io::stdout().lock();
    out.write_all(rows.as_bytes())?;
    let subjects = [SERVICE_SUBJECTS, KERNEL_SUBJECTS].concat();
    ryo_replay::report::write(&subjects, &rows, SIZE, &mut out)
}
fn main() -> IoResult<()> {
    let args = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect::<Vec<_>>();
    match args.as_slice() {
        [flag, ..] if flag == "--ordered-study" => {
            ordered_current::study(&Study::parse(&args)?)?;
        }
        [flag, count] if flag == "--divan-samples" => Divan::default()
            .sample_count(count.parse::<u32>().map_err(IoError::other)?)
            .run_benches(),
        [flag, count] if flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(IoError::other)?)?;
        }
        [] => {
            replay().map_err(IoError::other)?;
            growth(3)?;
        }
        _ => replay().map_err(IoError::other)?,
    }
    Ok(())
}

/// One full worker execution for each typed kernel over N and 4N input rows.
macro_rules! kernel_subjects {
    ($($name:ident => $variant:ident),+ $(,)?) => {
        const KERNEL_SUBJECTS:&[&str]=&[$(stringify!($name)),+];
        $(
        #[divan::bench(args=[SIZE,SIZE*4])]
        fn $name(bencher:divan::Bencher<'_,'_>,size:u32) {
            kernels::measure(bencher,size,ryo_operators::operator_catalog::types::OperatorName::$variant);
        }
        )+
    }
}
kernel_subjects!(
    kernel_antijoin => Antijoin,
    kernel_as_of => AsOf,
    kernel_axis => Axis,
    kernel_base => Base,
    kernel_capture => Capture,
    kernel_closure => Closure,
    kernel_cycles => Cycles,
    kernel_difference => Difference,
    kernel_extend => Extend,
    kernel_fits_rendered => FitsRendered,
    kernel_follow => Follow,
    kernel_group_count => GroupCount,
    kernel_group_digest => GroupDigest,
    kernel_group_max => GroupMax,
    kernel_group_min => GroupMin,
    kernel_group_ordinal => GroupOrdinal,
    kernel_intersection => Intersection,
    kernel_order => Order,
    kernel_ordered_dfs => OrderedDfs,
    kernel_ordered_match => OrderedMatch,
    kernel_prefixes => Prefixes,
    kernel_project => Project,
    kernel_rank => Rank,
    kernel_render_syntax => RenderSyntax,
    kernel_replace => Replace,
    kernel_rows => Rows,
    kernel_select => Select,
    kernel_source_matches => SourceMatches,
    kernel_span_between => SpanBetween,
    kernel_span_bounds => SpanBounds,
    kernel_subtree_class => SubtreeClass,
    kernel_union => Union,
    kernel_words => Words,
    kernel_worklist => Worklist,
);

/// Pair one syntax operation with its exact point and fixture.
macro_rules! syntax_case {
    ($suite:ident; SnapshotReplay, $case:ident, $manifest:ident, $op:literal, $point:literal) => {
        syntax_case!($suite; SnapshotReplay, $case, $manifest, $op, $point, |kit: ryo_replay::RecordingKit| {
            (crate::fixtures::bind_scan(crate::run_factory::empty_tree(), crate::fixtures::bind_words(kit),crate::fixtures::services), |observer| plan_snapshots(observer))
        });
    };
    ($suite:ident; $replay:ident, $case:ident, $manifest:ident, $op:literal, $point:literal) => {
        syntax_case!($suite; $replay, $case, $manifest, $op, $point, |kit:ryo_replay::RecordingKit| crate::fixtures::bind_scan(crate::run_factory::empty_tree(), crate::fixtures::bind_words(kit),crate::fixtures::services));
    };
    ($suite:ident; $replay:ident, $case:ident, $manifest:ident, $op:literal, $point:literal, $bind:expr) => {
        struct $case;
        impl PrefixTarget for $case {
            const OPERATION: OperationId = OperationId::new($op);
            const POINT: &'static str = $point;
        }
        $suite.run_with::<$replay<$case>, _>(&$manifest, $bind)?;
    };
}

/// Register each syntax entry with the capture and preparation phase it needs.
fn syntax_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    edge_replays(suite, directory)?;
    let aliases = Capture::manifest(&directory.join("prefix-aliases"));
    let bind_worker = |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            suites::worker::bind,
        )
    };
    suite.run_with::<WorkerReplay<true>, _>(&aliases, bind_worker)?;
    suite.run_with::<WorkerReplay<false>, _>(&aliases, bind_worker)?;
    let union = Capture::manifest(&directory.join("prefix-union"));
    let sibling = Capture::manifest(&directory.join("prefix-sibling"));
    syntax_case!(suite;
        PrefixReplay,
        BindSibling,
        sibling,
        "prepare.bind-sibling",
        "ryo_operators::prepare::concepts::prefix_probes::service::bind_sibling"
    );
    syntax_case!(suite;
        PrefixReplay,
        UnifyProbe,
        sibling,
        "prepare.unify-probe",
        "ryo_operators::prepare::concepts::prefix_semijoins::service::unify_single_reg_probed"
    );
    syntax_case!(suite;
        PrefixReplay,
        CompilePrefix,
        aliases,
        "prepare.compile-prefix",
        "ryo_operators::prepare::concepts::prefix::service::compile_program"
    );
    syntax_case!(suite;
        PrefixReplay,
        BindKinds,
        aliases,
        "prepare.bind-kinds",
        "ryo_operators::prepare::concepts::prefix_predicates::service::bind_kinds"
    );
    syntax_case!(suite;
        PrefixReplay,
        IndexPrefix,
        aliases,
        "prepare.index-prefix",
        "ryo_operators::prepare::concepts::prefix_anchors::service::finalize_program"
    );
    syntax_case!(suite;
        PrefixReplay,
        RegisterUnion,
        union,
        "prepare.register-union",
        "ryo_operators::prepare::concepts::prefix_expand::service::register_union_matcher"
    );
    syntax_case!(suite;
        HitReplay,
        WriteHits,
        aliases,
        "run.write-prefix-hits",
        "ryo_operators::run::concepts::prefix_materialize::service::write_hit_tuples"
    );
    syntax_case!(suite;
        HitReplay,
        DispatchHits,
        aliases,
        "run.materialize-prefix",
        "ryo_operators::run::concepts::prefix::service::try_materialize",
        |kit| fixtures::bind_scan(run_factory::empty_tree(), fixtures::bind_words(kit), suites::prefix::observed_worker)
    );
    struct ProbeUnion;
    impl PrefixTarget for ProbeUnion {
        const OPERATION: OperationId = OperationId::new("run.probe-union");
        const POINT: &'static str =
            "ryo_operators::run::concepts::prefix_union::service::eval_pending_union";
    }
    suite.run_with::<HitReplay<ProbeUnion, true>, _>(&union, |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            suites::prefix::observed_worker,
        )
    })?;
    syntax_case!(suite;
        HitReplay,
        UnionHits,
        union,
        "run.prefix-union",
        "ryo_operators::run::concepts::prefix_union::service::materialize_union"
    );
    Ok(())
}

/// Check each stage of the captured edge query against its ordered answer.
fn edge_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    let edge = Capture::manifest(&directory.join("prefix-edge"));
    suite.run_with::<PrefixMatchReplay, _>(&edge, |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            fixtures::services,
        )
    })?;
    suite.run_with::<StagesReplay, _>(&edge, |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            fixtures::services,
        )
    })?;
    syntax_case!(suite;
        HitReplay,
        SelectAnchor,
        edge,
        "run.select-anchor",
        "ryo_operators::run::concepts::prefix_match::service::select_rarest_anchor"
    );
    syntax_case!(suite;
        HitReplay,
        PatternDispatch,
        edge,
        "run.pattern-dispatch",
        "ryo_operators::run::concepts::prefix_pattern_walk::service::resolve_pattern_dispatch"
    );
    syntax_case!(suite;
        SnapshotReplay,
        SnapshotSteps,
        edge,
        "prepare.snapshot-steps",
        "ryo_operators::prepare::concepts::step_snapshot::service::snapshot_nodes"
    );
    syntax_case!(suite;
        SnapshotReplay,
        SnapshotPattern,
        edge,
        "prepare.snapshot-pattern",
        "ryo_operators::prepare::concepts::prefix_pattern_snapshot::service::snap_tree_pattern"
    );
    syntax_case!(suite;
        SnapshotReplay,
        SnapshotPrefix,
        edge,
        "prepare.snapshot-prefix",
        "ryo_operators::prepare::concepts::prefix_snapshot::service::snapshot_prefix"
    );
    syntax_case!(suite;
        SnapshotReplay,
        SnapshotGraph,
        edge,
        "prepare.snapshot-graph",
        "ryo_operators::snapshot::service::snapshot_prepared"
    );
    syntax_case!(suite;
        PrefixReplay,
        ActivePass,
        edge,
        "run.active-pass",
        "ryo_operators::run::concepts::prefix_eval::service::run_active_pass"
    );
    syntax_case!(suite;
        HitReplay,
        EvaluatePattern,
        edge,
        "run.evaluate-pattern",
        "ryo_operators::run::concepts::prefix_pattern_eval::service::eval_pending_matcher"
    );
    syntax_case!(suite;
        PrefixReplay,
        BindNodes,
        edge,
        "prepare.bind-nodes",
        "ryo_operators::prepare::concepts::prefix_fields::service::bind_nodes"
    );
    syntax_case!(suite;
        PrefixReplay,
        ResolvePattern,
        edge,
        "prepare.resolve-pattern",
        "ryo_operators::prepare::concepts::prefix_patterns::service::resolve_pair_inputs"
    );
    syntax_case!(suite;
        PrefixReplay,
        JoinPrefix,
        edge,
        "prepare.join-prefix",
        "ryo_operators::prepare::concepts::prefix_joins::service::compile_select_pair"
    );
    Ok(())
}

/// Use the same worker configuration for the graph and both codec directions.
fn plan_snapshots(kit: impl Instruments) -> impl SnapshotServicePort + Clone + Send + Sync {
    let trees = kernel_fixture::trees(kit.clone());
    run_factory::worker(kit, trees.lookup().clone()).snapshots()
}

/// Select the worker and output policies independently of union reconstruction.
fn transfer_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    suite.run_corpus_matrix_with::<UnionReplay, _>(directory, |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            active_kernel::workflow,
        )
    })?;
    let bind_union = |kit| {
        let (kit, words) = fixtures::bind_words(kit);
        (kit, words, run::restore_union::<_>)
    };
    suite.run_corpus_matrix_with::<WorkerFrameReplay, _>(directory, |kit| {
        let (kit, words) = fixtures::bind_words(kit);
        // Exclude the isolation probe from the publication measurement.
        (kit, words, |frame: RecordingKit, dictionaries, data| {
            run::restore_union(frame.at_point("operators.worker.frame"), dictionaries, data)
        })
    })?;
    suite.run_corpus_matrix_with::<WorkerWordsReplay, _>(directory, |kit| {
        (bind_union(kit), kernel_fixture::tables(Off))
    })?;
    suite.run_corpus_matrix_with::<WorkerWriteReplay, _>(directory, bind_union)?;
    suite.run_corpus_matrix_with::<OutputReplay, _>(directory, |kit| {
        // Time the complete transfer once. The independent run.finish-lazy case
        // records the production writer span without timing the column handoff.
        (bind_union(kit), writers::factory::new(Off))
    })?;
    Ok(())
}

/// Run planner workflows separately from the production component clocks.
fn preparation_replays(suite: &mut Suite, run_dir: &Path) -> Result<(), ReplayError> {
    suite
        .run_corpus_matrix_with::<DemandReplay<true>, _>(run_dir, kernel_prepare::observed_plan)?;
    suite.run_corpus_matrix_with::<PrepareReplay, _>(run_dir, |kit| {
        let catalog = run_factory::relation_catalog(kit.clone());
        let (kit, words) = fixtures::bind_words(kit);
        prepare::planner(kit, catalog, words)
    })?;
    suite.run_corpus_matrix_with::<CaptureLogicalReplay, _>(run_dir, |kit| {
        let catalog = run_factory::relation_catalog(kit.clone());
        let (kit, words) = fixtures::bind_words(kit);
        prepare::planner(
            kit.at_point(
                "ryo_operators::prepare::concepts::logical_program::service::capture_logical",
            ),
            catalog,
            words,
        )
    })?;
    suite.run_corpus_matrix_with::<DemandReplay, _>(run_dir, |kit| {
        let catalog = run_factory::relation_catalog(kit.clone());
        let (kit, words) = fixtures::bind_words(kit);
        prepare::planner(
            kit.at_point("ryo_operators::prepare::concepts::demands::service::collect_demands"),
            catalog,
            words,
        )
    })?;
    Ok(())
}

/// Check the unary, set and ordered dispatches against the complete archived worker answers.
fn paired_policies(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    let bind = |kit| {
        fixtures::bind_scan(
            run_factory::empty_tree(),
            fixtures::bind_words(kit),
            active_kernel::policy_services,
        )
    };
    suite.run_with::<HistoricalWorkerReplay<RenderPolicy>, _>(
        &Capture::manifest(&directory.join("render-syntax")),
        bind,
    )?;
    suite.run_with::<HistoricalWorkerReplay<GatherPolicy>, _>(
        &Capture::manifest(&directory.join("group-min")),
        bind,
    )?;
    suite.run_with::<HistoricalWorkerReplay<DifferencePolicy>, _>(
        &Capture::manifest(&directory.join("difference")),
        bind,
    )?;
    suite.run_with::<HistoricalWorkerReplay<AsOfPolicy>, _>(
        &Capture::manifest(&directory.join("as-of")),
        bind,
    )?;
    suite.run_with::<HistoricalWorkerReplay<OrderedMatchPolicy>, _>(
        &Capture::manifest(&directory.join("ordered-match")),
        bind,
    )?;
    Ok(())
}
