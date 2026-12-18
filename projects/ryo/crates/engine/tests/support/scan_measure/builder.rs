//! Real, language-backed scans with caller-controlled source and demand identity.
use crate::fake_store::Store;
use crate::graph;
use crate::program_builder::{base, col_glob_any, select_where};
use crate::scan_builder::{DemoHost, DemoProjectTables, RecordingSink};
use crate::subject::answers::types::RowKeeping;
use crate::subject::scan::interface::{
    ScanPreparationServicePort as _, ScanServicePort, ScanSessionServicePort as _,
    ScanWorkersServicePort as _, WorkerStateServicePort as _,
};
use crate::subject::scan::types::{
    BindingPlace, EnabledRule, EnabledRules, ExecutablePermission, FileAnswers, FileBytes,
    FileLanguage, FileRead, JobRules, ProjectNotes, RequestPlace, ScanInputs, ScanLanguage,
    ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::subject::screen::types::ScreenRequirements;
use crate::walk_fixture::DemoFileProject;
use crate::{program_builder, scan_builder, screen_fixture, walk_fixture};
use instrumentation::Off;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::Count;
use ryo_table::tables::types::WorkerShare;

/// Unique function tokens in source order.
pub(crate) fn build_source_with_rows(row_count: usize) -> Vec<u8> {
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
    (file_id, selection): (u32, u32),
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
                    selection: SelectionNumber::from(selection),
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

/// Per-file allocation and retained heap with the worker still open.
pub(crate) struct Sample {
    /// Blocks used to produce the answer.
    pub(crate) blocks: u64,
    /// Bytes retained once the answer and file borrow are released.
    pub(crate) live: usize,
}

/// Choose whether scans repeat the same file or add distinct path symbols.
#[derive(Clone, Copy)]
pub(crate) enum Paths {
    /// Exercise new path symbols on every call.
    Distinct,
    /// Isolate worker storage from growing path dictionaries.
    Same,
}
fn selected_function() -> Programs {
    // Project + Select over Function reads all N/4N rows (4*N vs 4*4N cells) through fill,
    // extent validation, screening, projection, and filtering while emitting 1 kept answer row.
    let rule_func = program_builder::local_planned_rule(
        0_u32,
        vec![
            base(0_u32),
            scan_builder::function_projection(),
            select_where(1_usize, col_glob_any("name", "fn_000")),
        ],
        2_usize,
        "file",
        0_u32,
        &["span"],
    );
    program_builder::build_programs(
        &[program_builder::catalog_plan_relation(Relation::Function)],
        &[rule_func],
        &scan_builder::KIND_NAMES,
    )
}

/// Run one job with caller-selected demand identities.
pub(crate) fn measure(mode: Paths, files: &[(&[u8], u32)]) -> Vec<Sample> {
    let service = scan_builder::scan_service(Off);
    let programs = selected_function();
    let (reqs, conn) = (
        ScreenRequirements::for_programs(&programs),
        walk_fixture::demo_connection("alpha", Off),
    );
    let linked =
        program_builder::linked_language("alpha", &scan_builder::KIND_NAMES, &[Relation::Function]);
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

    let count = match mode {
        Paths::Distinct => files.len(),
        Paths::Same => 1,
    };
    let names: Vec<_> = (0..count).map(|n| format!("src/file_{n:03}.ext")).collect();
    let paths: Vec<_> = names
        .iter()
        .map(|name| SourcePath::from(name.as_str()))
        .collect();
    let hosts: [DemoHost; 0] = [];
    let shared = scan_builder::prepare(&service, &hosts).share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &languages,
        targets: &targets,
        paths: &paths,
    });
    let mut samples = Vec::with_capacity(files.len());
    // Warm lazy shared indexes once before isolating the worker's own storage.
    let mut initial = service.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let _first = measure_scan_file(
        &service,
        &mut initial,
        (0, files[0].1),
        paths[0],
        files[0].0,
        places[0],
    );
    initial.close();
    let before_open = crate::live_bytes();
    let mut scratch = service.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );

    for (ordinal, &(source, selection)) in files.iter().enumerate() {
        let idx = match mode {
            Paths::Distinct => ordinal,
            Paths::Same => 0,
        };
        let blocks = measure_scan_file(
            &service,
            &mut scratch,
            (u32::try_from(idx).expect("test file index"), selection),
            paths[idx],
            source,
            places[0],
        );
        samples.push(Sample {
            blocks,
            live: crate::live_bytes(),
        });
    }
    scratch.close();
    assert_eq!(
        crate::live_bytes(),
        before_open,
        "worker storage must be released while the shared job is still alive"
    );
    samples
}
