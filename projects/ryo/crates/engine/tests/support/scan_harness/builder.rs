//! Contract-only `ScanService` session runner eliminating repetitive share/open boilerplate.

use crate::fake_store::Store;
use crate::program_builder::linked_language;
use crate::recorder::PointLog;
use crate::scan_builder::{
    DemoHost, DemoProjectTables, DemoScanEnv, RecordingSink, make_scan_binding, make_scan_file,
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
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_programs::Programs;
use ryo_relations::{catalog::types::Relation, cells::types::FileId};
use ryo_table::table::interface::TableServicePort;
use ryo_table::{table::types::Count, tables::types::WorkerShare};
use ryo_tree::trees::interface::TreesServicePort;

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

/// Shared scan service underlying the borrowed worker scratch.
type SessionService<S, Prefix, D, O, T, A, B> =
    ScanService<DemoScanEnv<S, Prefix, PointLog, D, O, T, A, B>>;

/// Active worker handle yielded by `with_scan_worker`.
pub(crate) struct ScanSession<
    's,
    'a,
    S: crate::subject::ScreenServicePort + 'static,
    Prefix: PrefixServicePort,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = PointLog>,
    O: ryo_symbols::intern::interface::InternServicePort<Instruments = instrumentation::Off>,
    B: ryo_programs::bind::interface::BindServicePort + 'static,
> {
    pub service: &'s SessionService<S, Prefix, D, O, T, A, B>,
    pub scratch: <SessionService<S, Prefix, D, O, T, A, B> as ScanWorkers>::Scratch<'s>,
    pub places: &'a [BindingPlace],
    pub sink: &'a mut RecordingSink,
    pub paths: &'a [SourcePath<'a>],
    pub observe: DemoFileProject,
    pub root: RootPath,
}

impl<
    T: TreesServicePort,
    A: TableServicePort + 'static,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = PointLog>,
    O: ryo_symbols::intern::interface::InternServicePort<Instruments = instrumentation::Off>,
    Prefix: PrefixServicePort,
    B: ryo_programs::bind::interface::BindServicePort + 'static,
    S: crate::subject::ScreenServicePort + 'static,
> ScanSession<'_, '_, S, Prefix, T, A, D, O, B>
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
pub(crate) fn with_scan_worker<F, Prefix, D, O, T, A, B, S>(
    service: &SessionService<S, Prefix, D, O, T, A, B>,
    log: &PointLog,
    spec: &ScanHarnessSpec<'_>,
    body: F,
) where
    S: crate::subject::ScreenServicePort + 'static,
    Prefix: PrefixServicePort,
    B: ryo_programs::bind::interface::BindServicePort + 'static,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = PointLog>,
    O: ryo_symbols::intern::interface::InternServicePort<Instruments = instrumentation::Off>,
    F: FnOnce(&mut ScanSession<'_, '_, S, Prefix, T, A, D, O, B>),
{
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
    shapes: [ryo_table::table::schema::Shape; 1],
    entries: Vec<String>,
}

impl crate::subject::HostTables for LargeTextHost {
    fn shapes(&self) -> &[ryo_table::table::schema::Shape] {
        &self.shapes
    }
    fn columns(
        &self,
        relation: ryo_operators::HostedNumber,
    ) -> Result<
        impl Iterator<Item = impl ExactSizeIterator<Item = ryo_engine::HostValue<'_>>>,
        crate::subject::FileRefusal,
    > {
        if relation != ryo_operators::HostedNumber::from(0_u32) {
            return Err(crate::subject::FileRefusal::Operator(
                ryo_operators::OperatorFault::MissingInput,
            ));
        }
        Ok(std::iter::once(self.entries.iter().map(|entry| {
            ryo_engine::HostValue::Text(ryo_symbols::lookup::types::TextBytes::from(
                entry.as_bytes(),
            ))
        })))
    }
}

/// Numbered language reader used by the large-host fixture.
type HostWalk<D, T> = ryo_language::NumberedWalk<
    crate::walk_fixture::DemoWalkFactory<instrumentation::Off, D>,
    instrumentation::Off,
    D,
    ryo_language::SymbolTableService,
    T,
>;

/// Opener for large text scans.
pub(crate) struct HostOpeners<
    T: TreesServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = instrumentation::Off>,
> {
    walk: std::sync::Arc<HostWalk<D, T>>,
}

impl<
    T: TreesServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = instrumentation::Off>,
> crate::subject::WholeFileOpeners for HostOpeners<T, D>
{
    type Instruments = instrumentation::Off;
    type Reader<'s> = ryo_language::TypedWalkReader<
        's,
        crate::walk_fixture::DemoWalkFactory<instrumentation::Off, D>,
        instrumentation::Off,
        D,
        ryo_language::SymbolTableService,
        T,
    >;

    fn open(&self, _: LanguageNumber) -> Self::Reader<'_> {
        self.walk.open_typed()
    }
}

/// `ScanEnv` wired to [`LargeTextHost`].
pub(crate) struct HostScanEnv<S, Prefix, D, T, A, B>(
    std::marker::PhantomData<(S, Prefix, D, T, A, B)>,
);
impl<
    T: TreesServicePort,
    A: TableServicePort + 'static,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = instrumentation::Off>,
    Prefix: PrefixServicePort,
    B: ryo_programs::bind::interface::BindServicePort,
    S: crate::subject::ScreenServicePort + 'static,
> crate::subject::ScanEnv for HostScanEnv<S, Prefix, D, T, A, B>
{
    type Host = LargeTextHost;
    type Project = DemoProjectTables;
    type Stores = Store;
    type Locate = T::Locate;
    type Openers = HostOpeners<T, D>;
    type ScreeningPass = crate::subject::ScreeningPassService<
        crate::scan_builder::DemoPassEnv<S, instrumentation::Off, D, T, A>,
    >;
    type Run = ryo_operators::RunService<
        ryo_operators::KernelsService<
            ryo_operators::CompareService<instrumentation::Off>,
            instrumentation::Off,
            D,
        >,
        ryo_operators::StopsService<instrumentation::Off, Prefix>,
        instrumentation::Off,
    >;
    type Bind = B;
    type PrepareScreens = S;
    type Catalog = ryo_relations::CatalogService;
    type Terms = ryo_relations::TermsService;
    type Operators = ryo_operators::OperatorCatalogService<instrumentation::Off>;
    type Symbols = ryo_language::SymbolTableService;
    type Instruments = instrumentation::Off;
    type Trees = T;
    type Table = A;
    type Dictionaries = D;
}

/// Builds a 320-entry `LargeTextHost` and its 1-column `Symbol` shape.
pub(crate) fn build_large_text_host() -> (ryo_table::table::schema::Shape, LargeTextHost) {
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ColumnName, ShapeColumn},
    };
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
pub(crate) fn build_host_scan_service() -> ScanService<
    HostScanEnv<
        impl crate::subject::ScreenServicePort + 'static,
        impl PrefixServicePort,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = instrumentation::Off>,
        impl TreesServicePort,
        impl TableServicePort,
        impl ryo_programs::bind::interface::BindServicePort,
    >,
> {
    use crate::program_builder::bind_with;
    use crate::screen_fixture::screen_with;
    use crate::subject::{ScanParts, ScreeningPassService};
    use crate::walk_fixture::DemoWalkFactory;
    use instrumentation::Off;
    use ryo_language::{NumberedWalk, SymbolTableService};
    use ryo_operators::{
        CompareService, KernelsService, OperatorCatalogService, RunService, StopsService,
    };
    use ryo_relations::{CatalogService, TermsService};
    use std::sync::Arc;

    let table = crate::fake_store::table(Off);
    let trees = ryo_tree::factory::new(Off, table.clone().row_lookup());
    ScanService::new(ScanParts {
        trees: trees.clone(),
        table: table.clone(),
        dictionaries: ryo_symbols::factory::new(Off),
        pass: ScreeningPassService::new(
            screen_with(Off, ryo_symbols::factory::new(Off)),
            SymbolTableService,
            ryo_symbols::factory::new(Off),
            table,
            &trees,
            Off,
        ),
        run: RunService::new(
            KernelsService::new(
                &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                CompareService::new(ryo_operators::FunctionItems::all(), Off),
                ryo_symbols::factory::new(Off),
                Off,
            ),
            StopsService::new(
                ryo_operators::FunctionItems::all(),
                ryo_operators::factory::new(Off, trees.lookup().clone()).prefix(),
                Off,
            ),
            Off,
        ),
        stores: Store::default(),
        bind: bind_with(
            Off,
            ryo_symbols::factory::new(Off),
            ryo_symbols::factory::new(Off),
        ),
        prepare_screens: screen_with(Off, ryo_symbols::factory::new(Off)),
        locate: trees.locate(),
        catalog: CatalogService,
        terms: TermsService,
        operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        symbols: SymbolTableService,
        openers: HostOpeners {
            walk: Arc::new(
                NumberedWalk::try_from((
                    DemoWalkFactory(Off, ryo_symbols::factory::new(Off)),
                    ryo_symbols::factory::new(Off),
                    || SymbolTableService,
                    Off,
                    trees,
                ))
                .expect("demo walk links"),
            ),
        },
        instruments: Off,
    })
}

/// Builds a `ScanBinding` referencing hosted supplier 0, table 0.
pub(crate) fn make_hosted_scan_binding(load: usize, rule: u32) -> crate::subject::ScanBinding {
    use ryo_operators::{HostedNumber, RuleOrdinal};
    use ryo_plan::lower::types::BindingSlice;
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
