//! DHAT heap allocation suite proving steady-state `ScanService::scan` allocates constant per-file blocks across N=8 and 4N=32 files.

use crate::program_builder::{
    base, build_programs, catalog_plan_relation, linked_language, local_planned_rule,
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
use ryo_relations::{FileId, Relation};
use ryo_table::{Count, WorkerShare};

/// Base file count `N` compared against `4N` files.
const BASE_FILES: usize = 8;
/// Four-times file count `4N`.
const QUAD_FILES: usize = BASE_FILES * 4;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

fn measure_scan_range<'a>(
    service: &'a crate::subject::ScanService<crate::scan_builder::DemoScanEnv<Off>>,
    scratch: &mut <crate::subject::ScanService<crate::scan_builder::DemoScanEnv<Off>> as ScanWorkers>::Scratch<'a>,
    paths: &[SourcePath<'_>],
    place: BindingPlace,
    range: std::ops::Range<usize>,
) -> (u64, usize) {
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
    let source_bytes = FileBytes::from(&b"fn_alpha fn_beta fn_gamma"[..]);
    let claimed = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let mut answers = FileAnswers::default();
    let before = blocks();
    let mut total_rows = 0_usize;
    for idx in range {
        answers.rules.clear();
        let file_id = FileId::from(u32::try_from(idx).expect("file id fits u32"));
        service
            .scan(
                make_scan_file(
                    file_id,
                    paths[idx],
                    claimed,
                    FileRead::Available {
                        bytes: source_bytes,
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
        assert_rows(&answers.rules[0].answer, 3_usize, "3 Function rows");
        total_rows += 3_usize;
    }
    (blocks() - before, total_rows)
}

#[test]
fn scan_steady_state_per_file_allocations_remain_constant_across_n_and_4n() {
    if !isolated(concat!(
        module_path!(),
        "::scan_steady_state_per_file_allocations_remain_constant_across_n_and_4n"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let service = scan_service(Off);
    let rule_func = local_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "file", 2_u32, &["span"]);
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
    let total_files = 1_usize + BASE_FILES + QUAD_FILES;
    let owned_paths: Vec<String> = (0..total_files)
        .map(|idx| format!("src/file_{idx:02}.ext"))
        .collect();
    let paths: Vec<SourcePath<'_>> = owned_paths
        .iter()
        .map(|path| SourcePath::from(path.as_str()))
        .collect();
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

    let _warm = measure_scan_range(&service, &mut scratch, &paths, places[0], 0..1);
    let (base_blocks, base_rows) = measure_scan_range(
        &service,
        &mut scratch,
        &paths,
        places[0],
        1..(1 + BASE_FILES),
    );
    let (quad_blocks, quad_rows) = measure_scan_range(
        &service,
        &mut scratch,
        &paths,
        places[0],
        (1 + BASE_FILES)..(1 + BASE_FILES + QUAD_FILES),
    );
    scratch.close();

    assert_eq!(
        (base_rows, quad_rows),
        (BASE_FILES * 3_usize, QUAD_FILES * 3_usize)
    );
    let base_per_file = base_blocks / u64::try_from(BASE_FILES).expect("N fits u64");
    let quad_per_file = quad_blocks / u64::try_from(QUAD_FILES).expect("4N fits u64");
    assert!(
        quad_per_file <= base_per_file + 1_u64,
        "per-file scan blocks must stay constant/bounded without column-buffer growth: base_per_file={base_per_file}, quad_per_file={quad_per_file}"
    );
}
