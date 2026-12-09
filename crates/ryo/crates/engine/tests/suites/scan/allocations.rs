//! DHAT heap allocation suite proving `ScanService::scan` has O(1) steady-state per-cell allocations when scaling row/cell count N=64 vs 4N=256 within a file.

use crate::program_builder::{
    base, build_programs, catalog_plan_relation, col_glob_any, linked_language, local_planned_rule,
    select_where,
};
use crate::scan_builder::{
    DemoHost, DemoProjectTables, RecordingSink, assert_rows, make_scan_binding, make_scan_file,
    scan_service,
};
use crate::screen_fixture::{available_offer, demo_fields, demo_kinds, screen_language};
use crate::subject::{
    BindingPlace, EnabledRule, EnabledRules, ExecutablePermission, FileAnswers, FileBytes,
    FileLanguage, FileRead, JobRules, ProjectNotes, RequestPlace, RowKeeping, Scan as _,
    ScanInputs, ScanLanguage, ScanLoad, ScanTarget, ScanWorkers, ScreenRequirements, Selection,
    SelectionNumber, SyntaxGate, WorkerState as _,
};
use crate::walk_fixture::{DemoFileProject, demo_connection};
use crate::{blocks, isolated};
use instrumentation::Off;
use ryo_language::{LanguageNumber, ProjectSearchScope, RootPath, SourcePath};
use ryo_operators::{OperatorCall, ProjectArguments, StepNumber};
use ryo_relations::{FileId, Relation};
use ryo_table::{ColumnName, Count, WorkerShare};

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

fn measure_scan_file<'a>(
    service: &'a crate::subject::ScanService<crate::scan_builder::DemoScanEnv<Off>>,
    scratch: &mut <crate::subject::ScanService<crate::scan_builder::DemoScanEnv<Off>> as ScanWorkers>::Scratch<'a>,
    file_id: u32,
    path: SourcePath<'_>,
    source: &[u8],
    place: BindingPlace,
) -> u64 {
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
    let before = blocks();
    service
        .scan(
            make_scan_file(
                FileId::from(file_id),
                path,
                claimed,
                FileRead::Available {
                    bytes: FileBytes::from(source),
                    executable: ExecutablePermission::NotExecutable,
                },
                EnabledRules {
                    selection: Selection::Common(SelectionNumber::from(0_u32)),
                    rules: &enabled,
                },
                &observe,
                &projects,
                ProjectNotes::Unwanted,
                Ok(ExecutablePermission::NotExecutable),
                &root,
            ),
            scratch,
            &mut answers,
            &mut sink,
        )
        .status
        .expect("scan ok");
    let used = blocks() - before;
    assert_rows(&answers.rules[0].answer, 1_usize, "1 matching fn_000 row");
    used
}

#[test]
fn scan_allocations_do_not_scale_with_row_and_cell_count_across_n_and_4n() {
    if !isolated(concat!(
        module_path!(),
        "::scan_allocations_do_not_scale_with_row_and_cell_count_across_n_and_4n"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let service = scan_service(Off);
    // Project + Select over Function reads all N/4N rows (4*N vs 4*4N cells) through fill,
    // extent validation, screening, projection, and filtering while emitting 1 kept answer row.
    let rule_func = local_planned_rule(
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
    let programs = build_programs(
        &[catalog_plan_relation(Relation::Function)],
        &[rule_func],
        &KIND_NAMES,
    );
    let (reqs, conn) = (ScreenRequirements::default(), demo_connection("alpha"));
    let linked = linked_language("alpha", &KIND_NAMES, &[Relation::Function]);
    let offers = [available_offer(Relation::Function)];
    let (kinds, fields) = (demo_kinds(), demo_fields());
    let screen_lang = screen_language(0_u32, &kinds, &fields, &offers);
    let languages = [ScanLanguage {
        connection: &conn,
        linked: &linked,
        screen: &screen_lang,
    }];
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &reqs,
    }];
    let bindings = [make_scan_binding(0_u32)];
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
    let shared = service.share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &languages,
        targets: &targets,
        paths: &paths,
        hosted: &hosts,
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
