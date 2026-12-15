//! Run the authenticated single-file operator workloads.
#[path = "../tests/support/run/builder.rs"]
mod builder;
#[path = "../tests/support/instruments/projection.rs"]
mod projection;
#[path = "../tests/support/tables/fake.rs"]
mod tables;
#[path = "../tests/support/run/operations.rs"]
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
use std::io;
use suites::{compare, kernels, operator_catalog, prepare, run, stops};

/// Restore and check the measured service and hot-operator boundaries.
fn replay() -> Result<(), ReplayError> {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let run_dir = manifest_dir.join("tests/fixtures/run");
    let kernels_dir = manifest_dir.join("tests/fixtures/kernels");
    let mut suite = ryo_replay::Suite::from_env(io::stdout())?;
    projection::function_file::register(&mut suite)?;
    let scalar_manifest =
        ryo_replay::Capture::manifest(&manifest_dir.join("tests/fixtures/compare/affix"));
    run::historical_worker_replays(&mut suite, &kernels_dir)?;
    let bind_scan = |kit| fixtures::bind_scan(builder::empty_tree(), kit, builder::prefix);
    let partition = ryo_replay::Capture::manifest(&kernels_dir.join("heavy-partition"));
    suite.run_with::<run::PartitionReplay<false>, _>(&partition, bind_scan)?;
    suite.run_with::<run::PartitionReplay<true>, _>(&partition, bind_scan)?;
    syntax_replays(&mut suite, &kernels_dir)?;
    let native_kind = ryo_replay::Capture::manifest(&kernels_dir.join("native-kind"));
    suite.run_with::<run::KindReplay<false>, _>(&native_kind, bind_scan)?;
    suite.run_with::<run::KindReplay<true>, _>(&native_kind, bind_scan)?;
    suite.run_with::<run::PlacesReplay, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("native-places")),
        bind_scan,
    )?;
    compare::register(&mut suite, &manifest_dir.join("tests/fixtures/compare"))?;
    suite.run::<compare::CompareReplay>(&scalar_manifest)?;
    suite.run_corpus_matrix::<operator_catalog::CatalogReplay>(&run_dir)?;
    suite.run_corpus_matrix_with::<prepare::PrepareReplay, _>(&run_dir, fixtures::bind_words)?;
    suite.run_corpus_matrix_with::<prepare::DemandReplay, _>(&run_dir, fixtures::bind_words)?;
    suite
        .run_corpus_matrix_with::<prepare::BindingReplay<prepare::Graph>, _>(&run_dir, bind_scan)?;
    suite.run_corpus_matrix_with::<prepare::BindingReplay<prepare::Project>, _>(
        &run_dir, bind_scan,
    )?;
    suite.run_corpus_matrix_with::<stops::StopsReplay, _>(&run_dir, fixtures::bind_worker)?;
    suite.run_corpus_matrix_with::<kernels::ProjectReplay, _>(&run_dir, fixtures::bind_worker)?;
    suite.run_corpus_matrix_with::<kernels::IsolatedReplay<kernels::ProjectReplay, kernels::Install>, _>(
        &run_dir, bind_scan,
    )?;
    suite.run_corpus_matrix_with::<kernels::IsolatedReplay<kernels::ProjectReplay, kernels::ResolveInput>,_>(
        &run_dir,bind_scan)?;
    suite
        .run_corpus_matrix_with::<kernels::IsolatedReplay<kernels::ProjectReplay, kernels::FirstRows>, _>(
            &run_dir, bind_scan,
        )?;
    suite.run_corpus_matrix_with::<run::UnionReplay, _>(&run_dir, fixtures::bind_worker)?;
    suite.run_corpus_matrix_with::<run::WorkerWriteReplay, _>(&run_dir, fixtures::bind_words)?;
    suite.run_corpus_matrix_with::<run::BoundItemReplay<true>, _>(&run_dir, bind_scan)?;
    suite.run_corpus_matrix_with::<run::BoundItemReplay<false>, _>(&run_dir, bind_scan)?;
    selection_replays(&mut suite, &kernels_dir)?;
    suite.finish()
}

/// Measure each selection and physical operator against its recorded fixture.
fn selection_replays(
    suite: &mut ryo_replay::Suite,
    kernels_dir: &std::path::Path,
) -> Result<(), ReplayError> {
    let bind_scan = |kit| fixtures::bind_scan(builder::empty_tree(), kit, builder::prefix);
    let select = ryo_replay::Capture::manifest(&kernels_dir.join("select"));
    suite.run_with::<kernels::SelectReplay, _>(&select, fixtures::bind_worker)?;
    let with_snapshots = |kit| (bind_scan(kit), |observer| plan_snapshots(observer));
    suite.run_with::<prepare::SelectionPlanReplay<prepare::StopMetadata>, _>(
        &select,
        with_snapshots,
    )?;
    suite.run_with::<prepare::SelectionPlanReplay<prepare::Partitions>, _>(
        &select,
        with_snapshots,
    )?;
    let band = ryo_replay::Capture::manifest(&kernels_dir.join("band"));
    suite.run_with::<prepare::BindingReplay<prepare::Expressions>, _>(&band, bind_scan)?;
    suite.run_with::<prepare::BindingReplay<prepare::Selection>, _>(&band, bind_scan)?;
    suite.run_with::<prepare::BindingReplay<prepare::Multiplicity>, _>(&band, bind_scan)?;
    suite.run_with::<prepare::BindingReplay<prepare::Candidates>, _>(&band, bind_scan)?;
    suite.run_with::<kernels::BandReplay, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("band")),
        fixtures::bind_worker,
    )?;
    suite.run_with::<kernels::AxisReplay, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("axis")),
        fixtures::bind_worker,
    )?;
    suite.run_with::<kernels::AntijoinReplay, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("antijoin")),
        fixtures::bind_worker,
    )?;
    suite.run_with::<kernels::CaptureReplay, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("capture")),
        fixtures::bind_worker,
    )?;
    suite.run_with::<kernels::IsolatedReplay<kernels::BandReplay>, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("band")),
        bind_scan,
    )?;
    suite.run_with::<kernels::IsolatedReplay<kernels::AxisReplay>, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("axis")),
        bind_scan,
    )?;
    suite.run_with::<kernels::IsolatedReplay<kernels::CaptureReplay>, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("capture")),
        bind_scan,
    )?;
    suite.run_with::<kernels::IsolatedReplay<kernels::AntijoinReplay>, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("antijoin")),
        bind_scan,
    )?;
    suite.run_with::<kernels::IsolatedReplay<kernels::AxisReplay, kernels::AxisWalk>, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("axis")),
        bind_scan,
    )?;
    suite.run_with::<kernels::IsolatedReplay<kernels::BandReplay, kernels::Pair>, _>(
        &ryo_replay::Capture::manifest(&kernels_dir.join("band")),
        bind_scan,
    )?;
    suite.run_with::<kernels::IsolatedReplay<kernels::BandReplay, kernels::SelectionScan>, _>(
        &band, bind_scan,
    )?;
    suite.run_with::<kernels::IsolatedReplay<kernels::BandReplay, kernels::Projection>, _>(
        &band, bind_scan,
    )?;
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
    run::worker_write_answers,
);
/// Collect all required native Divan observations and verify their roster.
fn growth(count: u32) -> io::Result<()> {
    use std::{
        io::Write as _,
        process::{Command, Stdio},
    };
    let table = Command::new(std::env::current_exe()?)
        .arg("--divan-samples")
        .arg(count.to_string())
        .stderr(Stdio::inherit())
        .output()?;
    if !table.status.success() {
        return Err(io::Error::other(format!("Divan exited {}", table.status)));
    }
    let rows = String::from_utf8(table.stdout).map_err(io::Error::other)?;
    let mut out = io::stdout().lock();
    out.write_all(rows.as_bytes())?;
    let subjects = [SERVICE_SUBJECTS, KERNEL_SUBJECTS].concat();
    ryo_replay::report::write(&subjects, &rows, SIZE, &mut out)
}
fn main() -> io::Result<()> {
    let args = std::env::args()
        .skip(1)
        .filter(|arg| arg != "--bench")
        .collect::<Vec<_>>();
    match args.as_slice() {
        [flag, ..] if flag == "--ordered-study" => {
            ordered_current::study(&ordered_study::Study::parse(&args)?)?;
        }
        [flag, count] if flag == "--divan-samples" => divan::Divan::default()
            .sample_count(count.parse::<u32>().map_err(io::Error::other)?)
            .run_benches(),
        [flag, count] if flag == "--sample-count" => {
            growth(count.parse::<u32>().map_err(io::Error::other)?)?;
        }
        [] => {
            replay().map_err(io::Error::other)?;
            growth(3)?;
        }
        _ => replay().map_err(io::Error::other)?,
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
            kernels::measure(bencher,size,ryo_operators::OperatorName::$variant);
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

use ryo_replay::{OperationId, ReplayError};
use suites::prefix::{HitReplay, PrefixReplay, PrefixTarget, SnapshotReplay};

/// Pair one syntax operation with its exact point and fixture.
macro_rules! syntax_case {
    ($suite:ident; SnapshotReplay, $case:ident, $manifest:ident, $op:literal, $point:literal) => {
        syntax_case!($suite; SnapshotReplay, $case, $manifest, $op, $point, |kit: ryo_replay::RecordingKit| {
            (crate::fixtures::bind_scan(crate::builder::empty_tree(),kit,crate::builder::prefix), |observer| plan_snapshots(observer))
        });
    };
    ($suite:ident; $replay:ident, $case:ident, $manifest:ident, $op:literal, $point:literal) => {
        syntax_case!($suite; $replay, $case, $manifest, $op, $point, |kit:ryo_replay::RecordingKit| crate::fixtures::bind_scan(crate::builder::empty_tree(),kit,crate::builder::prefix));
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
fn syntax_replays(
    suite: &mut ryo_replay::Suite,
    directory: &std::path::Path,
) -> Result<(), ReplayError> {
    edge_replays(suite, directory)?;
    let aliases = ryo_replay::Capture::manifest(&directory.join("prefix-aliases"));
    let bind_worker = |kit| fixtures::bind_scan(builder::empty_tree(), kit, suites::worker::bind);
    suite.run_with::<suites::worker::WorkerReplay<true>, _>(&aliases, bind_worker)?;
    suite.run_with::<suites::worker::WorkerReplay<false>, _>(&aliases, bind_worker)?;
    let union = ryo_replay::Capture::manifest(&directory.join("prefix-union"));
    let sibling = ryo_replay::Capture::manifest(&directory.join("prefix-sibling"));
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
        "ryo_operators::run::concepts::prefix::service::try_materialize"
    );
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
fn edge_replays(
    suite: &mut ryo_replay::Suite,
    directory: &std::path::Path,
) -> Result<(), ReplayError> {
    let edge = ryo_replay::Capture::manifest(&directory.join("prefix-edge"));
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
        "ryo_operators::prepare::concepts::snapshot::service::snapshot_prepared"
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
fn plan_snapshots(
    kit: impl instrumentation::Instruments,
) -> impl ryo_operators::SnapshotServicePort + Clone + Send + Sync {
    use ryo_operators::worker::interface::WorkerServicePort as _;
    use ryo_table::table::interface::TableServicePort as _;
    use ryo_tree::trees::interface::TreesServicePort as _;
    let tables = ryo_table::factory::new(
        kit.clone(),
        ryo_table::row_lookup::types::IndexSpare::default(),
    );
    let trees = ryo_tree::factory::new(kit.clone(), tables.row_lookup());
    ryo_operators::factory::new(kit, trees.lookup().clone()).snapshots()
}
