//! DHAT heap allocation suite proving `ScanServicePort::scan` and `file_inputs` scale without per-entry heap-box overhead.
use crate::fake_store::{self, Store};
use crate::program_factory::{base, select_where};
use crate::scan_factory::{DemoHost, DemoProjectTables, RecordingSink};
use crate::scan_measure::{self, Paths};
use crate::subject::answers::types::RowKeeping;
use crate::subject::scan::concepts::catalog_snapshot;
use crate::subject::scan::concepts::catalog_snapshot::interface::CatalogSnapshotServicePort as _;
use crate::subject::scan::concepts::file_inputs;
use crate::subject::scan::concepts::file_inputs::interface::{
    CacheResetServicePort as _, FileEvalSessionServicePort as _, FileInputsServicePort,
    FilePlanServicePort as _,
};
use crate::subject::scan::concepts::file_inputs::types::{
    FileFactCache, FileInputs, ProviderLoan, RefusalSlot,
};
use crate::subject::scan::concepts::file_relations;
use crate::subject::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::subject::scan::errors::PartialCause;
use crate::subject::scan::interface::{
    ScanPreparationServicePort as _, ScanSessionServicePort as _, ScanWorkersServicePort as _,
    WorkerStateServicePort as _,
};
use crate::subject::scan::types::{
    BindingPlace, EnabledRule, EnabledRules, ExecutablePermission, FileAnswers, FileBytes,
    FileLanguage, FileRead, JobRules, LanguageWalkSnapshot, PartialRead, ProjectNotes,
    RequestPlace, ScanInputs, ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::subject::screen::types::{
    Completeness, ParseRecovery, PositionWords, ProjectionCoverage, ScreenRequirements,
};
use crate::walk_fixture::DemoFileProject;
use crate::{graph, program_factory, scan_factory, subject, workers};
use dhat::HeapStats;
use instrumentation::Off;
use ryo_language::author::types::{
    ByteSlice, Bytes, ProjectSearchScope, RootPath, SourcePath, SyntaxCompleteness,
};
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as LanguageCatalogFill, FileFactsServicePort, NamedFillServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    FactAnswer, FileCompleteness, FillCompleteness, FillExtent, NamedRequest,
};
use ryo_language::{RenderOutcome, RenderRequest};
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as _;
use ryo_operators::prepare::types::{Demand, PreparedProgram};
use ryo_operators::run::types::TraversalFieldWords;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_plan::lower::types::StepNodes;
use ryo_programs::bind::types::{BoundParts, BoundPrograms, InputSource};
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::Missing;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::{ColumnName, Count};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::BTreeMap;

/// Base per-file fact row count `N` compared against `4N` rows.
const BASE_ROWS: usize = 64;
/// Four-times per-file fact row count `4N`.
const QUAD_ROWS: usize = BASE_ROWS * 4;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

#[test]
fn scan_allocations_do_not_scale_with_row_and_cell_count_across_n_and_4n() {
    if !crate::isolated(concat!(
        module_path!(),
        "::scan_allocations_do_not_scale_with_row_and_cell_count_across_n_and_4n"
    )) {
        return;
    }
    let _profiler = crate::profile("scan/row-scaling");

    let small_src = scan_measure::build_source_with_rows(BASE_ROWS);
    let large_src = scan_measure::build_source_with_rows(QUAD_ROWS);

    // Warm up on 4N so pooled column vectors, FileTree, and symbol dictionary reach steady state.
    let series = scan_measure::measure(
        Paths::Distinct,
        &[(&large_src, 0), (&small_src, 0), (&large_src, 0)],
    );
    let base_blocks = series[1].blocks;
    let quad_blocks = series[2].blocks;
    // Any per-row or per-cell allocation bug would add >= (4N - N) = 192 extra blocks.
    let delta = quad_blocks.saturating_sub(base_blocks);
    assert!(
        delta < u64::try_from(BASE_ROWS / 2_usize).expect("threshold fits u64"),
        "scan heap blocks must not scale linearly with row/cell count (N={BASE_ROWS} vs 4N={QUAD_ROWS}): base_blocks={base_blocks}, quad_blocks={quad_blocks}, delta={delta}"
    );
}

fn build_unique_lines_source(file_idx: usize, line_count: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(line_count * 72_usize);
    out.extend_from_slice(b"sentinel_hit\n");
    for line_idx in 1_usize..line_count {
        let line = format!(
            "unique_file_{file_idx:04}_line_{line_idx:03}_padding_payload_for_dhat_memory_bound\n"
        );
        out.extend_from_slice(line.as_bytes());
    }
    out
}

fn build_line_one_programs() -> Programs {
    let line_one_cond = PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            column: ColumnName::from("line".to_owned()),
            alias: SourceAlias::Unwritten,
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Number(
            PlanNumber::Whole(WholeNumber::from(1_i64)),
        ))),
    });
    let rule_line = program_factory::local_planned_rule(
        0_u32,
        vec![base(0_u32), select_where(0_usize, line_one_cond)],
        1_usize,
        "file",
        0_u32,
        &["line"],
    );
    program_factory::build_programs(
        &[program_factory::catalog_plan_relation(
            Relation::FilesystemLine,
        )],
        &[rule_line],
        &KIND_NAMES,
    )
}

#[test]
fn filesystem_line_does_not_accumulate_retained_memory_across_n_and_4n_files() {
    if !crate::isolated(concat!(
        module_path!(),
        "::filesystem_line_does_not_accumulate_retained_memory_across_n_and_4n_files"
    )) {
        return;
    }
    let _profiler = crate::profile("scan/filesystem-line");

    let service = scan_factory::scan_service(Off);
    let programs = build_line_one_programs();
    let reqs = ScreenRequirements::for_programs(&programs);
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &reqs,
    }];
    let bindings = [scan_factory::make_scan_binding(0_u32)];
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &places,
    }];
    let (base_files, quad_files) = (16_usize, 64_usize);
    let owned_paths = line_paths(quad_files);
    let paths: Vec<SourcePath<'_>> = owned_paths
        .iter()
        .map(|path| SourcePath::from(path.as_str()))
        .collect();
    let hosts: [DemoHost; 0] = [];
    let shared = scan_factory::prepare(&service, &hosts).share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &paths,
    });
    let (observe, root, projects) = (
        DemoFileProject(ProjectSearchScope::Undeclared),
        RootPath::from("/repo".to_owned()),
        [DemoProjectTables; 0],
    );
    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::EveryRow,
        request: RequestPlace::from(0_u32),
    }];
    let before_open_live = crate::live_bytes();
    let mut scratch = service.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let scan_one = |idx: usize, worker_scratch: &mut _| {
        let source = build_unique_lines_source(idx, 64_usize);
        let (mut sink, mut answers) = (RecordingSink::default(), FileAnswers::default());
        let read = FileRead::Available {
            bytes: FileBytes::from(source.as_slice()),
            executable: ExecutablePermission::NotExecutable,
        };
        let rules = EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: &enabled,
        };
        let file = scan_factory::make_scan_file(
            (
                FileId::from(u32::try_from(idx).expect("idx fits u32")),
                paths[idx],
            ),
            FileLanguage::Unclaimed,
            read,
            rules,
            ProjectNotes::Unwanted,
            Ok(ExecutablePermission::NotExecutable),
            &root,
        );
        let scan_outcome =
            scan_factory::bind(&service, &projects, &observe, &mut sink, worker_scratch)
                .scan(file, &mut answers);
        assert!(scan_outcome.status.is_ok(), "filesystem.line scan ok");
        scan_factory::assert_rows(&answers.rules[0].answer, 1_usize, "1 sentinel_hit line");
    };
    scan_one(0_usize, &mut scratch);
    let before_base = HeapStats::get();
    for idx in 1_usize..=base_files {
        scan_one(idx, &mut scratch);
    }
    let base_stats = HeapStats::get();
    for idx in (base_files + 1_usize)..=quad_files {
        scan_one(idx, &mut scratch);
    }
    let quad_stats = HeapStats::get();
    scratch.close();
    assert_bounded_retained_growth(
        base_files,
        quad_files,
        before_open_live,
        &before_base,
        &base_stats,
        &quad_stats,
    );
}

/// Verifies retained heap does not accumulate across N vs 4N files, total blocks scale linearly, and `scratch.close()` releases retained state.
fn assert_bounded_retained_growth(
    base_files: usize,
    quad_files: usize,
    before_open_live: usize,
    before_base: &HeapStats,
    base_stats: &HeapStats,
    quad_stats: &HeapStats,
) {
    let base_blocks = base_stats
        .total_blocks
        .saturating_sub(before_base.total_blocks);
    let total_delta = quad_stats
        .total_blocks
        .saturating_sub(base_stats.total_blocks);
    let extra_files = u64::try_from(quad_files - base_files).expect("extra files fit u64");
    let base_count = u64::try_from(base_files).expect("base files fit u64");
    assert!(
        base_blocks > 0_u64 && total_delta * base_count <= base_blocks * extra_files + base_count,
        "total blocks across N={base_files} vs 4N={quad_files} must scale at most linearly: base_blocks={base_blocks} extra_blocks={total_delta}",
    );
    let after_close_live = crate::live_bytes();
    let growth = quad_stats.curr_bytes.saturating_sub(base_stats.curr_bytes);
    assert!(
        growth <= 8_192_usize,
        "filesystem.line must not accumulate retained heap memory across N={base_files} vs 4N={quad_files}: base={} quad={} growth={growth} total_blocks_delta={total_delta} after_close_live={after_close_live}",
        base_stats.curr_bytes,
        quad_stats.curr_bytes,
    );
    assert!(
        after_close_live <= before_open_live && after_close_live < quad_stats.curr_bytes,
        "closing worker scratch must release retained scan state: before_open={before_open_live} before_close={} after_close={after_close_live}",
        quad_stats.curr_bytes,
    );
}

fn line_paths(last: usize) -> Vec<String> {
    (0_usize..=last)
        .map(|idx| format!("src/lines_{idx:03}.txt"))
        .collect()
}

struct UnusedFacts;
struct UnusedFill;
impl<W> From<(&mut UnusedFacts, W)> for UnusedFill {
    fn from((_facts, _sink): (&mut UnusedFacts, W)) -> Self {
        Self
    }
}
impl LanguageCatalogFill for UnusedFill {
    fn fill(self, _: Relation, _: &Demand, _: &mut Dictionary) -> FactAnswer {
        FactAnswer::Answered(FillExtent::Whole)
    }
}
impl NamedFillServicePort for UnusedFill {
    fn named(
        self,
        _: NamedRequest<'_, '_>,
    ) -> ryo_language::connection::concepts::facts::types::NamedFillOutcomes {
        ryo_language::connection::concepts::facts::types::NamedFillOutcomes::default()
    }
}
impl FileFactsServicePort for UnusedFacts {
    type Fill<'a, T>
        = UnusedFill
    where
        Self: 'a,
        T: TableFillServicePort + 'a;
    type Named<'a, 'b, T>
        = UnusedFill
    where
        Self: 'a,
        'b: 'a,
        T: TableFillServicePort + 'b;
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn notes(&mut self, _: &FileColumns, _: ByteSlice<'_>, _: &mut Bytes) {}
    fn render(
        &mut self,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

fn measure_demands_and_eval_turns<S>(
    inputs_svc: &S,
    snapshot: &CatalogSnapshot,
    tree_cols: &FileColumns,
    bound: &BoundPrograms,
    relation_count: usize,
    eval_turns: usize,
) -> (u64, u64, u64)
where
    S: FileInputsServicePort,
{
    let hosted = BTreeMap::new();
    let walk = LanguageWalkSnapshot::default();
    let mut cache = FileFactCache::<Store>::from(Count::from(snapshot.all.len()));

    let record_demands = |target_cache: &mut FileFactCache<Store>| {
        let inputs = FileInputs {
            file: FileId::from(0_u32),
            path: SourcePath::from("scaling.src"),
            source: FileBytes::from(b"".as_slice()),
            tree: tree_cols,
            parse: ParseRecovery::Whole,
            completeness: Completeness {
                kinds: ProjectionCoverage::Complete,
                fields: ProjectionCoverage::Complete,
                words: ProjectionCoverage::Complete,
            },
            position_words: PositionWords::NotProjected,
            kind_words: &[],
            field_words: TraversalFieldWords::Fixed(&[]),
            text_kinds: &[],
            bound,
            catalog: snapshot,
            hosted: &hosted,
            binding_hosted: &[],
            named_tables: &[],
            named_errors: &[],
            project_tables: &[],
            refusal_out: RefusalSlot::Ignored,
            walk: &walk,
            file_language: FileLanguage::Unclaimed,
        };
        let session = S::Eval::from((inputs_svc, ProviderLoan::<UnusedFacts>::Absent));
        let mut plan_inputs = session.plan(&inputs, target_cache);
        let before = crate::blocks();
        for idx in 0_usize..relation_count {
            let input_id = RelationInput::from(u32::try_from(idx).expect("idx fits u32"));
            drop(plan_inputs.facts(input_id));
        }
        let drained = plan_inputs.take_demanded_catalog();
        assert_eq!(drained.len(), relation_count);
        assert_eq!(plan_inputs.take_demanded_catalog(), []);
        crate::blocks() - before
    };

    // Measure demand vector growth without per-entry linked-box allocations.
    let demand_blocks = record_demands(&mut cache);

    // Measure repeated evaluate/drain/partial/reset reuse cycles across `eval_turns` turns.
    let mut buffers = workers::runner(Store::default().worker(WorkerShare(Count::from(1))), Off);
    let mut reset_writes = buffers.writes();
    let mut reset = S::Reset::from((inputs_svc, &mut reset_writes));
    reset.reset(&mut cache, Count::from(snapshot.all.len()));
    let before_evals = crate::blocks();
    for turn in 0_usize..eval_turns {
        let rel = snapshot.all[turn % snapshot.all.len()];
        inputs_svc.record_partial(
            &mut cache,
            rel,
            PartialRead {
                relation: rel.into(),
                cause: PartialCause::from(String::new()),
                lacking: Missing::Any,
            },
        );
    }
    let eval_blocks = crate::blocks() - before_evals;
    assert_eq!(
        Count::from(&cache),
        Count::from(eval_turns),
        "all partial entries must be recorded in contiguous log before clearing"
    );
    reset.reset(&mut cache, Count::from(snapshot.all.len()));
    assert_eq!(
        Count::from(&cache),
        Count::from(0_usize),
        "reset must clear accumulated partials while keeping slot capacity"
    );
    // Run repeated evaluate -> drain -> record_partial -> reset reuse cycles on the warmed cache.
    let before_reuse = crate::blocks();
    for cycle in 0_usize..4_usize {
        let _cycle_blocks = record_demands(&mut cache);
        let rel = snapshot.all[cycle % snapshot.all.len()];
        inputs_svc.record_partial(
            &mut cache,
            rel,
            PartialRead {
                relation: rel.into(),
                cause: PartialCause::from(String::new()),
                lacking: Missing::Any,
            },
        );
        assert_eq!(Count::from(&cache), Count::from(1_usize));
        reset.reset(&mut cache, Count::from(snapshot.all.len()));
        assert_eq!(Count::from(&cache), Count::from(0_usize));
    }
    let reuse_blocks = crate::blocks() - before_reuse;
    reset.release_all(&mut cache);
    assert_eq!(Count::from(&cache), Count::from(0_usize));
    (demand_blocks, eval_blocks, reuse_blocks)
}

#[test]
fn file_inputs_demand_and_partial_logs_scale_without_per_entry_box_allocations() {
    if !crate::isolated(concat!(
        module_path!(),
        "::file_inputs_demand_and_partial_logs_scale_without_per_entry_box_allocations"
    )) {
        return;
    }
    let _profiler = crate::profile("scan/file-inputs-contiguous-logs");

    let snapshot = catalog_snapshot::factory::new(graph::relations(Off), Off).capture();
    let inputs: Vec<InputSource> = snapshot
        .all
        .iter()
        .take(32_usize)
        .copied()
        .map(InputSource::Filled)
        .collect();
    assert_eq!(inputs.len(), 32_usize, "catalog has at least 32 relations");
    let bound = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs,
        bindings: Vec::new(),
    });
    let trees = fake_store::trees(Off);
    let tree = trees.empty();
    let inputs_svc = file_inputs::factory::new(
        file_relations::factory::new(workers::dictionaries(Off), fake_store::table(Off), Off),
        trees.lookup().clone(),
        subject::demand::factory::new(Off),
        Off,
    );

    // Warm up allocator state before comparing N vs 4N.
    let _warm = measure_demands_and_eval_turns(
        &inputs_svc,
        &snapshot,
        tree.as_ref(),
        &bound,
        8_usize,
        16_usize,
    );
    let (base_demand_blocks, base_partial_blocks, base_reuse_blocks) =
        measure_demands_and_eval_turns(
            &inputs_svc,
            &snapshot,
            tree.as_ref(),
            &bound,
            8_usize,
            16_usize,
        );
    let (quad_demand_blocks, quad_partial_blocks, quad_reuse_blocks) =
        measure_demands_and_eval_turns(
            &inputs_svc,
            &snapshot,
            tree.as_ref(),
            &bound,
            32_usize,
            64_usize,
        );

    // Contiguous Vec doubling adds <= 4 blocks between 8 and 32 distinct demanded relations (vs 24 boxed nodes)
    // and <= 6 blocks between 16 and 64 partial entries (vs 48 boxed nodes), and reuse cycles stay bounded.
    let demand_delta = quad_demand_blocks.saturating_sub(base_demand_blocks);
    assert!(
        demand_delta <= 8_u64,
        "demanded catalog log must scale with Vec doubling, not per-entry boxes: N=8 blocks={base_demand_blocks}, 4N=32 blocks={quad_demand_blocks}, delta={demand_delta}"
    );
    let partial_delta = quad_partial_blocks.saturating_sub(base_partial_blocks);
    assert!(
        partial_delta <= 8_u64,
        "partial read log must scale with Vec doubling, not per-entry boxes: P=16 blocks={base_partial_blocks}, 4P=64 blocks={quad_partial_blocks}, delta={partial_delta}"
    );
    let reuse_delta = quad_reuse_blocks.saturating_sub(base_reuse_blocks);
    assert!(
        reuse_delta <= 32_u64,
        "repeated evaluate/reset reuse cycles must scale with contiguous Vec doubling, not per-entry boxes: base={base_reuse_blocks}, quad={quad_reuse_blocks}, delta={reuse_delta}"
    );
}
