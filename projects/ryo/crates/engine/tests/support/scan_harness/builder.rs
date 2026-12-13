//! Contract-only `ScanService` session runner eliminating repetitive share/open boilerplate.

use crate::fake_store::Store;
use crate::program_builder::linked_language;
use crate::recorder::PointLog;
use crate::scan_builder::{
    DemoHost, DemoProjectTables, DemoScanEnv, RecordingSink, make_scan_binding, make_scan_file,
    scan_service,
};
use crate::screen_fixture::{available_offer, demo_fields, demo_kinds, screen_language};
use crate::subject::{
    BindingPlace, EnabledRule, EnabledRules, ExecutablePermission, FileAnswers, FileBytes,
    FileLanguage, FileRead, InputReadFailure, JobRules, ProjectNotes, RequestPlace, RowKeeping,
    Scan as _, ScanInputs, ScanLanguage, ScanLoad, ScanResult, ScanService, ScanTarget,
    ScanWorkers, ScreenRequirements, SelectionNumber, SyntaxGate, WorkerState as _,
};
use crate::walk_fixture::{DemoFileProject, demo_connection};
use ryo_language::{LanguageNumber, ProjectSearchScope, RootPath, SourcePath};
use ryo_programs::Programs;
use ryo_relations::{FileId, Relation};
use ryo_table::{Count, WorkerShare};

type HarnessStore = Store;

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

/// Configuration describing a single-language `ScanService` test harness.
pub(crate) struct ScanHarnessSpec<'a> {
    pub programs: &'a Programs,
    pub supplied_relations: &'a [Relation],
    pub offered_relations: &'a [Relation],
    pub rule_count: usize,
    pub unclaimed_count: usize,
    pub paths: &'a [SourcePath<'a>],
}

/// Active worker handle yielded by `with_scan_worker`.
pub(crate) struct ScanSession<'s, 'a> {
    pub service: &'s ScanService<DemoScanEnv<PointLog>>,
    pub scratch: <ScanService<DemoScanEnv<PointLog>> as ScanWorkers>::Scratch<'s>,
    pub places: &'a [BindingPlace],
    pub sink: &'a mut RecordingSink,
    pub paths: &'a [SourcePath<'a>],
    pub observe: DemoFileProject,
    pub root: RootPath,
}

impl ScanSession<'_, '_> {
    /// Scans an available claimed file and returns `(outcome, answers)`.
    pub(crate) fn scan_claimed(
        &mut self,
        file_idx: u32,
        bytes: &[u8],
        executable: ExecutablePermission,
        selection: SelectionNumber,
        rules: &[EnabledRule],
        notes: ProjectNotes,
    ) -> (ScanResult, FileAnswers<HarnessStore>) {
        self.scan_with_read(
            file_idx,
            FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            FileRead::Available {
                bytes: FileBytes::from(bytes),
                executable,
            },
            selection,
            rules,
            notes,
            Ok(executable),
        )
    }

    /// Scans a file with an explicit `FileLanguage`, `FileRead`, and executable result.
    #[expect(
        clippy::too_many_arguments,
        reason = "test helper mirrors ScanFile fields"
    )]
    pub(crate) fn scan_with_read(
        &mut self,
        file_idx: u32,
        language: FileLanguage,
        read: FileRead<'_>,
        selection: SelectionNumber,
        rules: &[EnabledRule],
        notes: ProjectNotes,
        executable: Result<ExecutablePermission, &InputReadFailure>,
    ) -> (ScanResult, FileAnswers<HarnessStore>) {
        let projects: [DemoProjectTables; 0] = [];
        let mut answers = FileAnswers::default();
        let outcome = self.service.scan(
            make_scan_file(
                FileId::from(file_idx),
                self.paths[usize::try_from(file_idx).unwrap_or(0_usize)],
                language,
                read,
                EnabledRules { selection, rules },
                &self.observe,
                &projects,
                notes,
                executable,
                &self.root,
            ),
            &mut self.scratch,
            &mut answers,
            self.sink,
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
pub(crate) fn with_scan_worker<F>(log: &PointLog, spec: &ScanHarnessSpec<'_>, body: F)
where
    F: FnOnce(&mut ScanSession<'_, '_>),
{
    let service = scan_service(log.clone());
    let (reqs, conn) = (
        ScreenRequirements::for_programs(spec.programs),
        demo_connection("alpha", log.clone()),
    );
    let linked = linked_language("alpha", &KIND_NAMES, spec.supplied_relations);
    let offers: Vec<_> = spec
        .offered_relations
        .iter()
        .map(|&rel| available_offer(rel))
        .collect();
    let (kinds, fields) = (demo_kinds(), demo_fields());
    let screen_lang = screen_language(0_u32, &kinds, &fields, &offers);
    let languages = [ScanLanguage {
        connection: &conn,
        linked: &linked,
        screen: &screen_lang,
    }];
    let loads = [ScanLoad {
        programs: spec.programs,
        requirements: &reqs,
    }];
    let bindings: Vec<_> = (0..spec.rule_count)
        .map(|idx| make_scan_binding(u32::try_from(idx).unwrap_or(0_u32)))
        .collect();
    let places: Vec<BindingPlace> = (0..spec.rule_count)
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
    let hosts: [DemoHost; 0] = [];
    let shared = service.share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &languages,
        targets: &targets,
        paths: spec.paths,
        hosted: &hosts,
    });
    let scratch = service.open(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    let mut sink = RecordingSink::default();
    let mut session = ScanSession {
        service: &service,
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
    shapes: [ryo_table::Shape; 1],
    entries: Vec<String>,
}

impl crate::subject::HostTables for LargeTextHost {
    fn shapes(&self) -> &[ryo_table::Shape] {
        &self.shapes
    }
    fn fill<W, K: instrumentation::Instruments>(
        &self,
        relation: ryo_operators::HostedNumber,
        words: &mut ryo_language::Dictionary<K>,
        fill: &mut W,
    ) -> Result<(), crate::subject::FileRefusal>
    where
        W: ryo_language::TableFill,
    {
        use ryo_symbols::{Intern as _, TextBytes};
        use ryo_table::CellWord;
        if relation != ryo_operators::HostedNumber::from(0_u32) {
            return Err(crate::subject::FileRefusal::Operator(
                ryo_operators::OperatorFault::MissingInput,
            ));
        }
        let mut col = fill.take();
        for entry in &self.entries {
            let id = words.intern(TextBytes::from(entry.as_bytes()));
            col.push(CellWord::from(u64::from(u32::from(id))));
        }
        fill.column(col);
        Ok(())
    }
}

/// Worker driving `DemoWalk` against `HostScanEnv`.
pub(crate) struct HostWorker<'s> {
    scan: &'s ScanService<HostScanEnv>,
    walk: &'s ryo_language::NumberedWalk<
        crate::walk_fixture::DemoWalk<instrumentation::Off>,
        instrumentation::Off,
        ryo_symbols::DictionaryFactory<instrumentation::Off>,
    >,
}

impl
    crate::subject::WholeFileWorker<
        Store,
        ryo_tree::LocateService<instrumentation::Off>,
        LargeTextHost,
        DemoProjectTables,
        instrumentation::Off,
    > for HostWorker<'_>
{
    fn scan<O>(
        &mut self,
        file: crate::subject::WorkerFile<
            '_,
            '_,
            Store,
            ryo_tree::LocateService<instrumentation::Off>,
            LargeTextHost,
            DemoProjectTables,
            O,
            instrumentation::Off,
        >,
    ) -> ScanResult
    where
        O: ryo_language::FileProject,
    {
        let mut reader = self.walk.open_typed();
        self.scan.visit_file(file, &mut reader)
    }
}

/// Opener spawning `HostWorker` instances for `LargeTextHost` tests.
pub(crate) struct HostOpeners {
    walk: std::sync::Arc<
        ryo_language::NumberedWalk<
            crate::walk_fixture::DemoWalk<instrumentation::Off>,
            instrumentation::Off,
            ryo_symbols::DictionaryFactory<instrumentation::Off>,
        >,
    >,
}

impl
    crate::subject::WholeFileOpeners<
        Store,
        ryo_tree::LocateService<instrumentation::Off>,
        LargeTextHost,
        DemoProjectTables,
        ScanService<HostScanEnv>,
        instrumentation::Off,
    > for HostOpeners
{
    type Worker<'s> = HostWorker<'s>;

    fn open<'s>(
        &'s self,
        _language: LanguageNumber,
        scan: &'s ScanService<HostScanEnv>,
    ) -> Self::Worker<'s> {
        HostWorker {
            scan,
            walk: &self.walk,
        }
    }
}

/// `ScanEnv` wired to [`LargeTextHost`].
pub(crate) struct HostScanEnv;
impl crate::subject::ScanEnv for HostScanEnv {
    type Host = LargeTextHost;
    type Project = DemoProjectTables;
    type Stores = Store;
    type Locate = ryo_tree::LocateService<instrumentation::Off>;
    type Openers = HostOpeners;
    type ScreeningPass = crate::subject::ScreeningPassService<
        crate::scan_builder::DemoPassEnv<instrumentation::Off>,
    >;
    type Run = ryo_operators::RunService<
        ryo_operators::KernelsService<
            ryo_operators::CompareService<instrumentation::Off>,
            instrumentation::Off,
        >,
        ryo_operators::StopsService<instrumentation::Off>,
        instrumentation::Off,
    >;
    type Bind = ryo_programs::BindService<crate::program_builder::BuilderEnv<instrumentation::Off>>;
    type PrepareScreens = crate::subject::ScreenService<
        crate::screen_fixture::RecordedScreenEnv<instrumentation::Off>,
    >;
    type Catalog = ryo_relations::CatalogService;
    type Terms = ryo_relations::TermsService;
    type Operators = ryo_operators::OperatorCatalogService<instrumentation::Off>;
    type Symbols = ryo_language::SymbolTableService;
    type Instruments = instrumentation::Off;
    type Trees = ryo_tree::FileTreeFactory<instrumentation::Off>;
    type Dictionaries = ryo_symbols::DictionaryFactory<instrumentation::Off>;
}

/// Builds a 320-entry `LargeTextHost` and its 1-column `Symbol` shape.
pub(crate) fn build_large_text_host() -> (ryo_table::Shape, LargeTextHost) {
    use ryo_table::{CellKind, ColumnName, Shape, ShapeColumn};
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

/// Builds a `ScanService<HostScanEnv>` wired to `DemoWalk`.
pub(crate) fn build_host_scan_service() -> ScanService<HostScanEnv> {
    use crate::program_builder::bind_service;
    use crate::screen_fixture::screen_service;
    use crate::subject::{ScanParts, ScreeningPassService};
    use crate::walk_fixture::DemoWalk;
    use instrumentation::Off;
    use ryo_language::{NumberedWalk, SymbolTableService};
    use ryo_operators::{
        CompareService, KernelsService, OperatorCatalogService, RunService, StopsService,
    };
    use ryo_relations::{CatalogService, TermsService};
    use ryo_tree::LocateService;
    use std::sync::Arc;

    ScanService::new(ScanParts {
        trees: ryo_tree::FileTreeFactory::new(Off),
        dictionaries: ryo_symbols::DictionaryFactory::new(Off),
        pass: ScreeningPassService::new(
            screen_service(Off),
            SymbolTableService,
            ryo_tree::FileTreeFactory::new(Off),
            Off,
        ),
        run: RunService::new(
            KernelsService::new(CompareService::new(Off), Off),
            StopsService::new(Off),
            Off,
        ),
        stores: Store::default(),
        bind: bind_service(Off),
        prepare_screens: screen_service(Off),
        locate: LocateService::new(Off),
        catalog: CatalogService,
        terms: TermsService,
        operators: OperatorCatalogService::new(Off),
        symbols: SymbolTableService,
        openers: HostOpeners {
            walk: Arc::new(
                NumberedWalk::new(DemoWalk(Off), ryo_symbols::DictionaryFactory::new(Off), Off)
                    .expect("demo walk links"),
            ),
        },
        instruments: Off,
    })
}

/// Builds a `ScanBinding` referencing hosted supplier 0, table 0.
pub(crate) fn make_hosted_scan_binding(load: usize, rule: u32) -> crate::subject::ScanBinding {
    use ryo_operators::{HostedNumber, RuleOrdinal};
    use ryo_plan::BindingSlice;
    crate::subject::ScanBinding {
        load: Count::from(load),
        rule: RuleOrdinal::from(rule),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([crate::subject::HostSource {
            supplier: Count::from(0_usize),
            table: HostedNumber::from(0_u32),
        }]),
        layout: crate::subject::BindingLayout::NoneNeeded,
        given: Box::new([]),
    }
}
