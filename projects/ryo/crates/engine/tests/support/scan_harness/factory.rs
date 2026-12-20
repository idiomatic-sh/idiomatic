//! Contract-only `ScanService` session runner eliminating repetitive share/open boilerplate.
use crate::fake_store::Store;
use crate::graph;
use crate::recorder::PointLog;
use crate::scan_factory::{DemoHost, DemoProjectTables, RecordingSink};
use crate::subject::answers::types::RowKeeping;
use crate::subject::host_tables::interface::HostTablesServicePort;
use crate::subject::scan::errors::FileRefusal;
use crate::subject::scan::interface::{
    ScanPreparationServicePort as _, ScanServicePort, ScanSessionServicePort as _,
    WorkerStateServicePort as _,
};
use crate::subject::scan::types::{
    BindingLayout, BindingPlace, EnabledRule, EnabledRules, ExecutablePermission, FileAnswers,
    FileBytes, FileLanguage, FileRead, HostSource, InputReadFailure, JobRules, ProjectNotes,
    RequestPlace, ScanBinding, ScanInputs, ScanLanguage, ScanLoad, ScanResult, ScanTarget,
    SelectionNumber, SyntaxGate,
};
use crate::subject::screen::types::ScreenRequirements;
use crate::walk_fixture::DemoFileProject;
use crate::{program_factory, scan_factory, screen_fixture, walk_fixture};
use instrumentation::Off;
use ryo_engine::host_tables::types::HostValue;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::BindingSlice;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

type HarnessStore = Store;

/// Configuration describing a single-language `ScanService` test harness.
pub(crate) struct ScanHarnessSpec<'a> {
    pub programs: &'a Programs,
    pub supplied_relations: &'a [Relation],
    pub offered_relations: &'a [Relation],
    pub rule_count: usize,
    pub unclaimed_count: usize,
    pub paths: &'a [SourcePath<'a>],
}

/// Active worker handle yielded by the scan harness.
pub(crate) struct ScanSession<
    's,
    'a,
    S: ScanServicePort<
            Instruments = PointLog,
            Host = DemoHost,
            Project = DemoProjectTables,
            Store = Store,
        >,
> {
    pub service: &'s S,
    pub scratch: S::Scratch<'s>,
    pub places: &'a [BindingPlace],
    pub sink: &'a mut RecordingSink,
    pub paths: &'a [SourcePath<'a>],
    pub observe: DemoFileProject,
    pub root: RootPath,
}

impl<
    S: ScanServicePort<
            Instruments = PointLog,
            Host = DemoHost,
            Project = DemoProjectTables,
            Store = Store,
        >,
> ScanSession<'_, '_, S>
{
    /// Scans an available claimed file and returns `(outcome, answers)`.
    pub(crate) fn scan_claimed(
        &mut self,
        file_idx: u32,
        bytes: &[u8],
        executable: ExecutablePermission,
        selection: SelectionNumber,
        rules: &[EnabledRule],
        notes: ProjectNotes,
    ) -> (ScanResult, FileAnswers<<HarnessStore as Tables>::Answers>) {
        self.scan_with_read(
            file_idx,
            FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            FileRead::Available {
                bytes: FileBytes::from(bytes),
                executable,
            },
            EnabledRules { selection, rules },
            notes,
            Ok(executable),
        )
    }

    /// Scans a file with an explicit `FileLanguage`, `FileRead`, and executable result.
    pub(crate) fn scan_with_read(
        &mut self,
        file_idx: u32,
        language: FileLanguage,
        read: FileRead<'_>,
        rules: EnabledRules<'_>,
        notes: ProjectNotes,
        executable: Result<ExecutablePermission, &InputReadFailure>,
    ) -> (ScanResult, FileAnswers<<HarnessStore as Tables>::Answers>) {
        let projects: [DemoProjectTables; 0] = [];
        let mut answers = FileAnswers::default();
        let outcome = scan_factory::bind(
            self.service,
            &projects,
            &self.observe,
            self.sink,
            &mut self.scratch,
        )
        .scan(
            scan_factory::make_scan_file(
                (
                    FileId::from(file_idx),
                    self.paths[usize::try_from(file_idx).unwrap_or(0_usize)],
                ),
                language,
                read,
                rules,
                notes,
                executable,
                &self.root,
            ),
            &mut answers,
        );
        (outcome, answers)
    }
}

/// Builds one `EnabledRule` entry.
pub(crate) fn enabled_rule(
    binding: BindingPlace,
    syntax: SyntaxGate,
    rows: RowKeeping,
    request: u32,
) -> EnabledRule {
    EnabledRule {
        binding,
        syntax,
        rows,
        request: RequestPlace::from(request),
    }
}

/// Runs `body` inside an opened `ScanService` worker for `spec`, closing the worker on exit.
pub(crate) fn with_scan_worker<F, S>(
    service: &S,
    log: &PointLog,
    spec: &ScanHarnessSpec<'_>,
    body: F,
) where
    S: ScanServicePort<
            Instruments = PointLog,
            Host = DemoHost,
            Project = DemoProjectTables,
            Store = Store,
        >,
    F: FnOnce(&mut ScanSession<'_, '_, S>),
{
    let bindings: Vec<_> = (0..spec.rule_count)
        .map(|idx| scan_factory::make_scan_binding(u32::try_from(idx).unwrap_or(0_u32)))
        .collect();
    with_scan_bindings(service, log, spec, &bindings, &[], body);
}

/// Open the same worker with explicit binding sources and their hosts.
pub(crate) fn with_scan_bindings<F, S>(
    service: &S,
    log: &PointLog,
    spec: &ScanHarnessSpec<'_>,
    bindings: &[ScanBinding],
    hosts: &[DemoHost],
    body: F,
) where
    S: ScanServicePort<
            Instruments = PointLog,
            Host = DemoHost,
            Project = DemoProjectTables,
            Store = Store,
        >,
    F: FnOnce(&mut ScanSession<'_, '_, S>),
{
    let (reqs, conn) = (
        ScreenRequirements::for_programs(spec.programs),
        walk_fixture::demo_connection("alpha", log.clone()),
    );
    let linked = program_factory::linked_language(
        "alpha",
        &scan_factory::KIND_NAMES,
        spec.supplied_relations,
    );
    let offers: Vec<_> = spec
        .offered_relations
        .iter()
        .map(|&rel| screen_fixture::available_offer(rel))
        .collect();
    let (kinds, fields) = (screen_fixture::demo_kinds(), screen_fixture::demo_fields());
    let screen_lang = screen_fixture::screen_language(0_u32, &kinds, &fields, &offers);
    let languages = [ScanLanguage {
        vocabulary: &graph::vocabulary(&conn, Off),
        linked: &linked,
        screen: &screen_lang,
    }];
    let loads = [ScanLoad {
        programs: spec.programs,
        requirements: &reqs,
    }];
    let places: Vec<BindingPlace> = (0..bindings.len())
        .map(|idx| BindingPlace(Count::from(idx)))
        .collect();
    let claimed = FileLanguage::Claimed(LanguageNumber::from(0_u32));
    let mut targets = Vec::new();
    if spec.unclaimed_count > 0_usize {
        targets.push(ScanTarget {
            language: FileLanguage::Unclaimed,
            bindings: &places[0..spec.unclaimed_count],
        });
    }
    targets.push(ScanTarget {
        language: claimed,
        bindings: &places,
    });
    let shared = scan_factory::prepare(service, hosts).share(ScanInputs {
        loads: &loads,
        bindings,
        languages: &languages,
        targets: &targets,
        paths: spec.paths,
    });
    let scratch = service.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let mut sink = RecordingSink::default();
    let mut session = ScanSession {
        service,
        scratch,
        places: &places,
        sink: &mut sink,
        paths: spec.paths,
        observe: DemoFileProject(ProjectSearchScope::Undeclared),
        root: RootPath::from("/repo".to_owned()),
    };
    body(&mut session);
    session.scratch.close();
}

/// Host-table double serving >300 interned `Symbol` entries for dictionary-alignment testing.
pub(crate) struct LargeTextHost {
    shapes: [Shape; 1],
    entries: Vec<String>,
}

impl HostTablesServicePort for LargeTextHost {
    fn shapes(&self) -> &[Shape] {
        &self.shapes
    }
    fn columns(
        &self,
        relation: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        if relation != HostedNumber::from(0_u32) {
            return Err(FileRefusal::Operator(OperatorFault::MissingInput));
        }
        Ok(std::iter::once(self.entries.iter().map(|entry| {
            HostValue::Text(TextBytes::from(entry.as_bytes()))
        })))
    }
}

/// Builds a 320-entry `LargeTextHost` and its 1-column `Symbol` shape.
pub(crate) fn build_large_text_host() -> (Shape, LargeTextHost) {
    let host_shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("entry".to_owned()),
        kind: CellKind::Symbol,
    }]);
    let entries: Vec<String> = (0_usize..320_usize)
        .map(|idx| format!("host_entry_{idx:03}"))
        .collect();
    let host = LargeTextHost {
        shapes: [host_shape.clone()],
        entries,
    };
    (host_shape, host)
}

/// Builds a `ScanService<HostScanEnv>` wired to `DemoWalkFactory`.
pub(crate) fn build_host_scan_service() -> impl ScanServicePort<
    Instruments = Off,
    Host = LargeTextHost,
    Project = DemoProjectTables,
    Store = Store,
> {
    scan_factory::for_host::<LargeTextHost, _, _>(Off, Store::default())
}

/// Builds a `ScanBinding` referencing hosted supplier 0, table 0.
pub(crate) fn make_hosted_scan_binding(load: usize, rule: u32) -> ScanBinding {
    ScanBinding {
        load: Count::from(load),
        rule: RuleOrdinal::from(rule),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([HostSource {
            supplier: Count::from(0_usize),
            table: HostedNumber::from(0_u32),
        }]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    }
}

/// Scan a series of files in a single worker and check each independent answer.
pub(crate) fn visit_files(files: &[(&[u8], u32, usize)]) -> PointLog {
    let log = PointLog::default();
    let rule = program_factory::local_planned_rule(
        0_u32,
        vec![
            program_factory::base(0_u32),
            scan_factory::function_projection(),
        ],
        1_usize,
        "file",
        0_u32,
        &["span"],
    );
    let programs = program_factory::build_programs(
        &[program_factory::catalog_plan_relation(Relation::Function)],
        &[rule],
        &scan_factory::KIND_NAMES,
    );
    let names: Vec<_> = (0..files.len())
        .map(|n| format!("src/file_{n:03}.ext"))
        .collect();
    let paths: Vec<_> = names
        .iter()
        .map(|name| SourcePath::from(name.as_str()))
        .collect();
    let spec = ScanHarnessSpec {
        programs: &programs,
        supplied_relations: &[Relation::Function],
        offered_relations: &[Relation::Function],
        rule_count: 1,
        unclaimed_count: 0,
        paths: &paths,
    };
    with_scan_worker(
        &scan_factory::scan_service(log.clone()),
        &log,
        &spec,
        |session| {
            let enabled = [enabled_rule(
                session.places[0],
                SyntaxGate::AcceptedOnly,
                RowKeeping::EveryRow,
                0_u32,
            )];
            for (idx, &(source, selection, expected)) in files.iter().enumerate() {
                let (scan, answers) = session.scan_claimed(
                    u32::try_from(idx).expect("test index"),
                    source,
                    ExecutablePermission::NotExecutable,
                    SelectionNumber::from(selection),
                    &enabled,
                    ProjectNotes::Unwanted,
                );
                scan.status.expect("file scan");
                scan_factory::assert_rows(&answers.rules[0].answer, expected, "all functions");
            }
        },
    );
    log.assert_all_balanced();
    log
}
