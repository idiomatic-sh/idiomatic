//! End-to-end unit tests for `ScanService`, `ScanWorkers`, and `WorkerState`.

#[cfg(test)]
#[path = "../../tests/support/tables/fake.rs"]
pub(crate) mod fake_store;

use super::concepts::file_lend::service_test::TestReader;

use crate::{
    BindingLayout, BindingPlace, CarrySource, CarryTable, CrossFileSink, CutFrontier, EnabledRule,
    EnabledRules, ExecutablePermission, FactAccess, FileAnswers, FileBytes, FileLanguage, FileLend,
    FileRead, FileRefusal, FileTablesRequest, HostTables, JobRules, ManifestRole, ProjectFileRead,
    ProjectNotes, ProjectTables, RequestPlace, RowKeeping, ScanBinding, ScanEnv, ScanError,
    ScanFile, ScanInputs, ScanLoad, ScanParts, ScanScratch, ScanServicePort, ScanTarget,
    ScreenFile, ScreenRequirements, ScreenScratch, ScreenServicePort as Screen, ScreenTarget,
    ScreenedFile, ScreeningPassServicePort, Screens, SelectionNumber, SyntaxGate, Verdict,
    WholeFileOpeners, WitnessAvailability, WorkerState as _,
};
use fake_store::{Store, TestTable};
use instrumentation::Off;
use ryo_language::{
    Bytes, FilePath, FileProject, LanguageNaming, LanguageNumber, ManifestText, NoteRequest,
    ObservedEntries, ObservedEntryState, ProjectSearchScope, RootPath, SourcePath,
    SymbolTableService,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    FileBuffers, HostedNumber, OperatorCatalogService, OperatorFault, PlanInputs, PlanNodeId,
    PreparedProgram, Resources, RuleOrdinal, Run,
};
use ryo_plan::{
    lower::types::{BindingNumber, BindingSlice},
    partition::types::RuleCut,
};
use ryo_programs::{
    BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule, Programs, RuleReads,
    bind::interface::BindServicePort,
};
use ryo_relations::{CatalogService, TermsService, catalog::types::Relation, cells::types::FileId};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::{
    table::{
        errors::TableError,
        schema::{ColumnNumber, Shape},
        types::Count,
    },
    table_fill::interface::TableFillServicePort as TableFill,
    tables::types::WorkerShare,
};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

type TestStore = Store;

const UNDECLARED: ProjectSearchScope = ProjectSearchScope::Undeclared;

#[derive(Clone, Copy, Default)]
struct TestStub(bool);

impl HostTables for TestStub {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<
        impl Iterator<Item = impl ExactSizeIterator<Item = crate::HostValue<'_>>>,
        FileRefusal,
    > {
        Ok(std::iter::empty::<std::iter::Empty<crate::HostValue<'_>>>())
    }
}

impl<K: instrumentation::Instruments> ProjectTables<K> for TestStub {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    fn witness<W>(
        &self,
        _: Relation,
        _: SourcePath<'_>,
        _: FileId,
        _: &mut Dictionary,
        _: &mut W,
    ) -> WitnessAvailability
    where
        W: TableFill,
    {
        WitnessAvailability::Unavailable
    }
    fn file_tables<O, W>(
        &self,
        _request: FileTablesRequest<'_, O, W>,
    ) -> Result<ProjectFileRead, FileRefusal>
    where
        O: FileProject,
        W: TableFill,
    {
        if self.0 {
            Err(FileRefusal::OverBudget)
        } else {
            Ok(ProjectFileRead::default())
        }
    }
}
impl FileProject for TestStub {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &UNDECLARED
    }
}
impl Screen for TestStub {
    fn prepare_screens(
        &self,
        _: &Programs,
        _: &ScreenRequirements,
        _: &BoundPrograms,
        _: &[RuleOrdinal],
        _: ScreenTarget<'_>,
        _: &mut Dictionary,
    ) -> Screens {
        Screens::empty()
    }
    fn contents<F>(
        &self,
        _: &Screens,
        _: &[BindingNumber],
        _: &F,
        _: &mut ScreenScratch,
        _: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
    fn checks<F>(
        &self,
        _: &Screens,
        _: &[BindingNumber],
        _: &F,
        _: &mut ScreenScratch,
        _: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
}
impl ScreeningPassServicePort<Off> for TestStub {
    fn pass<S, L, H, P, O, F>(
        &self,
        _: &ScanFile<'_, P, O>,
        _: FileLend<'_, '_, F>,
        _: &mut ScanScratch<'_, S, L, H, (), Off>,
    ) -> ScreenedFile
    where
        S: ryo_table::worker_tables::interface::WorkerTablesServicePort,
        L: ryo_tree::locate::interface::LocateServicePort,
        P: ProjectTables<Off>,
        O: FileProject,
        F: FactAccess,
    {
        ScreenedFile::from(Vec::new())
    }
}
impl BindServicePort for TestStub {
    fn bind(&self, _: &Programs, request: BindRequest<'_>, _: &mut Dictionary) -> BoundPrograms {
        let entries = request
            .bindings
            .iter()
            .map(|rule| BindEntry {
                rule: rule.rule,
                binding: rule.binding,
                result: Ok(BoundRule {
                    cut: RuleCut::FileLocal,
                    emit: BoundEmit {
                        node: PlanNodeId::from(0_u32),
                        subject: ColumnNumber::from(0_u32),
                        key: Box::new([]),
                    },
                    reads: RuleReads {
                        filled: Box::new([]),
                        declared: Box::new([]),
                        tree: Box::new([]),
                        hosted: Box::new([]),
                    },
                    crossings: Box::new([]),
                }),
            })
            .collect();
        ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
            Vec::new(),
            entries,
        )
    }
}
struct StubRun<Prefix>(Prefix);

impl<Prefix: PrefixServicePort> Run<TestStore> for StubRun<Prefix> {
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.0
    }
    fn run(
        &self,
        _: &PreparedProgram,
        _: PlanNodeId,
        _: &mut FileBuffers<TestStore>,
        _: &mut impl PlanInputs<TestStore>,
        _: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
    fn as_of_excluding(
        &self,
        _: &PreparedProgram,
        _: PlanNodeId,
        _: &[ryo_table::table::types::CellWord],
        _: &mut FileBuffers<TestStore>,
        _: &mut impl PlanInputs<TestStore>,
        _: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
}
struct StubWorker {
    reader: TestReader,
    deliveries: Arc<AtomicUsize>,
}
impl ryo_language::TypedReader for StubWorker {
    fn visit(
        &mut self,
        visit: ryo_language::VisitRequest<'_>,
        symbols: &mut ryo_language::Symbols,
        consume: &mut impl ryo_language::NumberedConsumer,
    ) -> Result<(), ryo_language::WalkError> {
        std::mem::replace(&mut self.reader, TestReader::Deliver(1))
            .visit(visit, symbols, consume)?;
        assert_eq!(self.deliveries.fetch_add(1, Ordering::Relaxed), 0);
        Ok(())
    }
}
#[derive(Clone, Default)]
struct AbortOpeners {
    opens: Arc<AtomicUsize>,
    deliveries: Arc<AtomicUsize>,
}
impl WholeFileOpeners for AbortOpeners {
    type Instruments = Off;
    type Reader<'s> = StubWorker;
    fn open(&self, _: LanguageNumber) -> Self::Reader<'_> {
        assert_eq!(self.opens.fetch_add(1, Ordering::Relaxed), 0);
        StubWorker {
            reader: TestReader::Abort,
            deliveries: Arc::clone(&self.deliveries),
        }
    }
}
#[derive(Default)]
pub(super) struct RecordingSink {
    pub(super) manifests: Vec<(FileId, ManifestText)>,
    pub(super) carry_calls: usize,
    pub(super) carry_failure: Option<TableError>,
    pub(super) states: Vec<(BindingPlace, bool, bool)>,
}

impl<K: instrumentation::Instruments> CrossFileSink<TestStore, K> for RecordingSink {
    fn carry<'t>(
        &mut self,
        _: CarrySource<'_>,
        _: &mut FileBuffers<TestStore>,
        _: FileId,
        _: impl IntoIterator<Item = CarryTable<'t, TestTable>>,
    ) -> Result<(), TableError>
    where
        TestTable: 't,
    {
        self.carry_calls += 1_usize;
        match self.carry_failure.take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
    fn frontier(
        &mut self,
        _: FileId,
        binding: BindingPlace,
        _: RequestPlace,
        part: CutFrontier<'_>,
    ) {
        self.states.push((
            binding,
            matches!(part, CutFrontier::Refused(_)),
            matches!(part, CutFrontier::SyntaxRejected),
        ));
    }
    fn notes(&mut self, _: FileId, _: LanguageNumber, _: Bytes) {}
    fn manifest(&mut self, file: FileId, text: ManifestText) {
        self.manifests.push((file, text));
    }
}
struct TestEnv<Prefix, D, A, T>(std::marker::PhantomData<(Prefix, D, A, T)>);
impl<
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    A: ryo_table::table::interface::TableServicePort,
    T: ryo_tree::trees::interface::TreesServicePort,
    Prefix: PrefixServicePort,
> ScanEnv for TestEnv<Prefix, D, A, T>
{
    type Trees = T;
    type Table = A;
    type Dictionaries = D;
    type Host = TestStub;
    type Project = TestStub;
    type Openers = AbortOpeners;
    type Stores = Store;
    type Run = StubRun<Prefix>;
    type Bind = TestStub;
    type PrepareScreens = TestStub;
    type Catalog = CatalogService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Locate = T::Locate;
    type Instruments = Off;
}

#[test]
fn scan_opens_only_demanded_language_groups_and_handles_layout_faults() {
    let openers = AbortOpeners::default();
    let stub = TestStub::default();
    let stores = Store::default();
    let trees = fake_store::trees(Off);
    let locate = trees.locate();
    let service = super::factory::new(ScanParts::<TestEnv<_, _, _, _>, _> {
        pass: stub,
        run: StubRun(ryo_operators::factory::new(Off, trees.lookup().clone()).prefix()),
        stores,
        bind: stub,
        prepare_screens: stub,
        locate,
        catalog: CatalogService,
        terms: TermsService,
        operators: test_catalog(),
        symbols: SymbolTableService,
        openers: openers.clone(),
        dictionaries: ryo_symbols::factory::new(Off),
        table: fake_store::table(Off),
        trees,
        instruments: Off,
    });
    check(&service);
    assert_eq!(openers.opens.load(Ordering::Relaxed), 1);
    assert_eq!(openers.deliveries.load(Ordering::Relaxed), 1);
}

fn check(
    service: &impl ScanServicePort<
        Instruments = Off,
        Store = TestStore,
        Host = TestStub,
        Project = TestStub,
    >,
) {
    let programs = test_programs();
    let reqs = ScreenRequirements::for_programs(&programs);
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &reqs,
    }];
    let bindings = [ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(0_u32),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::Selected(Count::from(0_usize)),
        given: Box::new([]),
    }];
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [
        FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        FileLanguage::Unclaimed,
    ]
    .map(|language| ScanTarget {
        language,
        bindings: &places,
    });
    let (hosts, paths) = ([], [SourcePath::from("project.manifest")]);
    let language = make_language();
    let languages = [crate::ScanLanguage {
        connection: &language.connection,
        linked: &language.linked,
        screen: &language.screen,
    }];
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
    assert_eq!(
        scratch.open_counters().requirement_bindings,
        Count::from(2_usize)
    );
    let (observe, root) = (TestStub(false), RootPath::from("/repo".to_owned()));
    let (mut findings, mut sink) = (FileAnswers::default(), RecordingSink::default());
    let mut file = test_file(&observe, &root);
    assert_eq!(
        service
            .scan(file, &mut scratch, &mut findings, &mut sink)
            .status,
        Ok(())
    );
    assert_eq!(scratch.opened_languages(), Vec::new());
    file.project = ProjectNotes::Wanted {
        manifest: ManifestRole::Manifest,
    };
    assert_eq!(
        service
            .scan(file, &mut scratch, &mut findings, &mut sink)
            .status,
        Ok(())
    );
    assert_eq!(scratch.opened_languages(), vec![FileLanguage::Unclaimed]);
    assert_eq!(sink.manifests.len(), 1_usize);
    check_worker_recovery(service, file, &mut scratch, &mut findings, &mut sink);

    let failing = [TestStub(true)];
    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    file.project = ProjectNotes::Unwanted;
    file.rules = EnabledRules {
        selection: SelectionNumber::from(1_u32),
        rules: &enabled,
    };
    file.project_tables = &failing;
    assert_eq!(
        service
            .scan(file, &mut scratch, &mut findings, &mut sink)
            .status,
        Err(ScanError::ProjectTables(FileRefusal::OverBudget))
    );
    scratch.close();
}

fn check_worker_recovery<'s, S>(
    service: &'s S,
    file: ScanFile<'_, TestStub, TestStub>,
    scratch: &mut S::Scratch<'s>,
    findings: &mut FileAnswers<TestStore>,
    sink: &mut RecordingSink,
) where
    S: ScanServicePort<Store = TestStore, Host = TestStub, Project = TestStub, Instruments = Off>,
{
    let claimed = ScanFile {
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        ..file
    };
    let aborted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        service.scan(claimed, scratch, findings, sink)
    }));
    let payload = aborted.expect_err("the language reader aborted");
    assert!(matches!(
        payload.downcast_ref::<TestReader>(),
        Some(TestReader::Abort)
    ));
    assert!(
        scratch
            .opened_languages()
            .contains(&FileLanguage::Unclaimed)
    );
    let recovered = service.scan(claimed, scratch, findings, sink);
    recovered
        .status
        .expect("the same claimed file succeeds on retry");
    assert_eq!(sink.manifests.len(), 2_usize);
}

/// Root the unobserved engine tests in the same typed operator collection.
pub(crate) fn test_catalog() -> OperatorCatalogService<Off> {
    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off)
}

/// Build a worker whose scalar operations and comparison share the chosen functions.
pub(crate) fn test_kernels() -> ryo_operators::KernelsService<
    ryo_operators::CompareService<Off>,
    Off,
    impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
> {
    kernels_with(ryo_symbols::factory::new(Off))
}
pub(crate) fn kernels_with<D>(
    dictionaries: D,
) -> ryo_operators::KernelsService<ryo_operators::CompareService<Off>, Off, D>
where
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
{
    let functions = ryo_operators::FunctionItems::all();
    let compare = ryo_operators::CompareService::new(functions.clone(), Off);
    ryo_operators::KernelsService::new(
        &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        compare,
        dictionaries,
        Off,
    )
}

/// Prepare an engine test graph with ordinary operator recipes.
pub(crate) fn test_prepare() -> ryo_operators::PrepareService<
    ryo_operators::KernelsService<
        ryo_operators::CompareService<Off>,
        Off,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    >,
    Off,
    impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
> {
    ryo_operators::PrepareService::new(test_kernels(), ryo_symbols::factory::new(Off), Off)
}

#[test]
fn scan_fixture_borrows_ordered_rows_from_a_single_posting_list() {
    use ryo_table::table::types::{CellKind, CellWord, ColumnName, RowNumber, ShapeColumn};
    use ryo_table::table_read::interface::TableReadServicePort as _;

    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("value".to_owned()),
        kind: CellKind::Number,
    }]);
    let words = [9, 0, 9, u64::MAX, 9, 0].map(CellWord::from);
    let table = fake_store::LocalTable::new(
        shape,
        words.len(),
        Store::written_contents(vec![words.to_vec()]),
        fake_store::NoCount,
    );
    let reader = fake_store::TestReader::local(&table, false);
    let rows = |key| reader.rows_of(0.into(), CellWord::from(key)).0;
    let nine = rows(9_u64);
    assert_eq!(nine, [0, 2, 4].map(RowNumber::from));
    assert_eq!(rows(0), [1, 5].map(RowNumber::from));
    assert_eq!(rows(u64::MAX), [RowNumber::from(3)]);
    assert_eq!(rows(8), &[]);
    assert_eq!(reader.rows_of(1.into(), 9.into()).0, &[]);
    assert!(std::ptr::eq(nine, rows(9)));
}

struct TestLanguage {
    connection: ryo_language::LanguageConnection,
    linked: ryo_programs::LinkedLanguage,
    screen: crate::ScreenLanguage<'static>,
}
fn make_language() -> TestLanguage {
    let connection = crate::cross_file::concepts::population::service_test::test_connection();
    let linked = ryo_programs::LinkedLanguage {
        vocabulary: ryo_relations::description::types::KindVocabulary {
            language: ryo_relations::description::types::LanguageName::from(
                "unsupported-lang".to_owned(),
            ),
            kinds: Vec::new(),
            fields: Vec::new(),
            fixed: Vec::new(),
        },
        supplies: Vec::new(),
        declares: Vec::new(),
    };
    let screen = crate::ScreenLanguage {
        language: LanguageNumber::from(0_u32),
        kinds: &[],
        fields: &[],
        words: ryo_language::SourceWords::Undeclared,
        relations: &[],
    };

    TestLanguage {
        connection,
        linked,
        screen,
    }
}

fn test_programs() -> Programs {
    let dict_service = ryo_symbols::factory::new(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    let frozen = dict_service.freeze(dict);
    ryo_programs::programs(frozen, absent, Vec::new(), Vec::new())
}

fn test_file<'a>(observe: &'a TestStub, root: &'a RootPath) -> ScanFile<'a, TestStub, TestStub> {
    ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("project.manifest"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"manifest=1"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: &[],
        },
        naming: LanguageNaming::Detected,
        observe,
        project_tables: &[],
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root,
    }
}
