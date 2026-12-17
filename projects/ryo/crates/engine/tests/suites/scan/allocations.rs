//! DHAT heap allocation suite proving `ScanServicePort::scan` has O(1) steady-state per-cell allocations when scaling row/cell count N=64 vs 4N=256 within a file.
use crate::fake_store::Store;
use crate::graph;
use crate::program_builder::{base, col_glob_any, select_where};
use crate::scan_builder::{DemoHost, DemoProjectTables, RecordingSink};
use crate::subject::scan::interface::{
    ScanPreparationServicePort as _, ScanServicePort, ScanSessionServicePort as _,
    ScanWorkersServicePort as _, WorkerStateServicePort as _,
};
use crate::subject::scan::types::{
    BindingPlace, EnabledRule, EnabledRules, ExecutablePermission, FileAnswers, FileBytes,
    FileLanguage, FileRead, JobRules, ProjectNotes, RequestPlace, RowKeeping, ScanInputs,
    ScanLanguage, ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::subject::screen::types::ScreenRequirements;
use crate::walk_fixture::DemoFileProject;
use crate::{program_builder, scan_builder, screen_fixture, walk_fixture};
use dhat::HeapStats;
use instrumentation::Off;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::{ColumnName, Count};
use ryo_table::tables::types::WorkerShare;

/// Base per-file fact row count `N` compared against `4N` rows.
const BASE_ROWS: usize = 64;
/// Four-times per-file fact row count `4N`.
const QUAD_ROWS: usize = BASE_ROWS * 4;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

fn project_cols(step: usize, columns: &[&str]) -> OperatorCall {
    OperatorCall::Project(ProjectArguments {
        from: StepNumber::from(step),
        columns: columns
            .iter()
            .map(|name| ColumnName::from((*name).to_owned()))
            .collect(),
    })
}

fn build_source_with_rows(row_count: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(row_count * 8_usize);
    for idx in 0_usize..row_count {
        if idx > 0_usize {
            out.push(b' ');
        }
        let token = format!("fn_{idx:03}");
        out.extend_from_slice(token.as_bytes());
    }
    out
}

fn measure_scan_file<'a, S>(
    service: &'a S,
    scratch: &mut S::Scratch<'a>,
    file_id: u32,
    path: SourcePath<'_>,
    source: &[u8],
    place: BindingPlace,
) -> u64
where
    S: ScanServicePort<
            Instruments = Off,
            Host = DemoHost,
            Project = DemoProjectTables,
            Store = Store,
        >,
{
    let (observe, root, projects) = (
        DemoFileProject(ProjectSearchScope::Undeclared),
        RootPath::from("/repo".to_owned()),
        [DemoProjectTables; 0],
    );
    let mut sink = RecordingSink::default();
    let enabled = [EnabledRule {
        binding: place,
        syntax: SyntaxGate::AcceptedOnly,
        rows: RowKeeping::EveryRow,
        request: RequestPlace::from(0_u32),
    }];
    let claimed = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let mut answers = FileAnswers::default();
    answers.rules.reserve(4_usize);
    let before = crate::blocks();
    scan_builder::bind(service, &projects, &observe, &mut sink, scratch)
        .scan(
            scan_builder::make_scan_file(
                (FileId::from(file_id), path),
                claimed,
                FileRead::Available {
                    bytes: FileBytes::from(source),
                    executable: ExecutablePermission::NotExecutable,
                },
                EnabledRules {
                    selection: SelectionNumber::from(0_u32),
                    rules: &enabled,
                },
                ProjectNotes::Unwanted,
                Ok(ExecutablePermission::NotExecutable),
                &root,
            ),
            &mut answers,
        )
        .status
        .expect("scan ok");
    let used = crate::blocks() - before;
    scan_builder::assert_rows(&answers.rules[0].answer, 1_usize, "1 matching fn_000 row");
    used
}

#[test]
fn scan_allocations_do_not_scale_with_row_and_cell_count_across_n_and_4n() {
    if !crate::isolated(concat!(
        module_path!(),
        "::scan_allocations_do_not_scale_with_row_and_cell_count_across_n_and_4n"
    )) {
        return;
    }
    let _profiler = crate::profile("scan/row-scaling");

    let service = scan_builder::scan_service(Off);
    // Project + Select over Function reads all N/4N rows (4*N vs 4*4N cells) through fill,
    // extent validation, screening, projection, and filtering while emitting 1 kept answer row.
    let rule_func = program_builder::local_planned_rule(
        0_u32,
        vec![
            base(0_u32),
            project_cols(0_usize, &["file", "span", "name"]),
            select_where(1_usize, col_glob_any("name", "fn_000")),
        ],
        2_usize,
        "file",
        0_u32,
        &["span"],
    );
    let programs = program_builder::build_programs(
        &[program_builder::catalog_plan_relation(Relation::Function)],
        &[rule_func],
        &KIND_NAMES,
    );
    let (reqs, conn) = (
        ScreenRequirements::for_programs(&programs),
        walk_fixture::demo_connection("alpha", Off),
    );
    let linked = program_builder::linked_language("alpha", &KIND_NAMES, &[Relation::Function]);
    let offers = [screen_fixture::available_offer(Relation::Function)];
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let languages = [ScanLanguage {
        vocabulary: &graph::vocabulary(&conn, Off),
        linked: &linked,
        screen: &screen_lang,
    }];
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &reqs,
    }];
    let bindings = [scan_builder::make_scan_binding(0_u32)];
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [ScanTarget {
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        bindings: &places,
    }];
    let paths = [
        SourcePath::from("src/warm.ext"),
        SourcePath::from("src/rows_n.ext"),
        SourcePath::from("src/rows_4n.ext"),
    ];
    let hosts: [DemoHost; 0] = [];
    let shared = scan_builder::prepare(&service, &hosts).share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &languages,
        targets: &targets,
        paths: &paths,
    });
    let mut scratch = service.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );

    let small_src = build_source_with_rows(BASE_ROWS);
    let large_src = build_source_with_rows(QUAD_ROWS);

    // Warm up on 4N so pooled column vectors, FileTree, and symbol dictionary reach steady state.
    let _warm = measure_scan_file(
        &service,
        &mut scratch,
        0_u32,
        paths[0],
        &large_src,
        places[0],
    );
    let base_blocks = measure_scan_file(
        &service,
        &mut scratch,
        1_u32,
        paths[1],
        &small_src,
        places[0],
    );
    let quad_blocks = measure_scan_file(
        &service,
        &mut scratch,
        2_u32,
        paths[2],
        &large_src,
        places[0],
    );
    scratch.close();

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
    let rule_line = program_builder::local_planned_rule(
        0_u32,
        vec![base(0_u32), select_where(0_usize, line_one_cond)],
        1_usize,
        "file",
        0_u32,
        &["line"],
    );
    program_builder::build_programs(
        &[program_builder::catalog_plan_relation(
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

    let service = scan_builder::scan_service(Off);
    let programs = build_line_one_programs();
    let reqs = ScreenRequirements::for_programs(&programs);
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &reqs,
    }];
    let bindings = [scan_builder::make_scan_binding(0_u32)];
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &places,
    }];
    let (base_files, quad_files) = (16_usize, 64_usize);
    let owned_paths: Vec<String> = (0_usize..=quad_files)
        .map(|idx| format!("src/lines_{idx:03}.txt"))
        .collect();
    let paths: Vec<SourcePath<'_>> = owned_paths
        .iter()
        .map(|path| SourcePath::from(path.as_str()))
        .collect();
    let hosts: [DemoHost; 0] = [];
    let shared = scan_builder::prepare(&service, &hosts).share(ScanInputs {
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
        let file = scan_builder::make_scan_file(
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
            scan_builder::bind(&service, &projects, &observe, &mut sink, worker_scratch)
                .scan(file, &mut answers);
        assert!(scan_outcome.status.is_ok(), "filesystem.line scan ok");
        scan_builder::assert_rows(&answers.rules[0].answer, 1_usize, "1 sentinel_hit line");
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
