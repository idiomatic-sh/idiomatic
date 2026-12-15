//! End-to-end unit tests for `ScanService`, `ScanWorkers`, and `WorkerState`.

#[cfg(test)]
#[path = "../../tests/support/tables/fake.rs"]
pub(crate) mod fake_store;

use super::concepts::file_lend::service_test::TestReader;
use crate::{
    BindingLayout, BindingPlace, CarrySource, CarryTable, CrossFileSink, CutFrontier, EnabledRule,
    EnabledRules, ExecutablePermission, FactAccess, FileAnswers, FileBytes, FileLanguage, FileLend,
    FileRead, FileRefusal, FileTablesRequest, HostTables, JobRules, ManifestRole, ProjectFileRead,
    ProjectNotes, ProjectTables, RequestPlace, RowKeeping, Scan as _, ScanBinding, ScanEnv,
    ScanError, ScanFile, ScanInputs, ScanLoad, ScanParts, ScanScratch, ScanService, ScanTarget,
    ScanWorkers as _, ScreenFile, ScreenRequirements, ScreenScratch, ScreenServicePort as Screen,
    ScreenTarget, ScreenedFile, ScreeningPass, Screens, SelectionNumber, SyntaxGate, Verdict,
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
impl<L: ryo_tree::locate::interface::LocateServicePort> ScreeningPass<TestStore, L, Self, Self, Off>
    for TestStub
{
    fn pass<O, F>(
        &self,
        _: &ScanFile<'_, Self, O>,
        _: FileLend<'_, '_, F>,
        _: &mut ScanScratch<'_, TestStore, L, Self, (), Off>,
    ) -> ScreenedFile
    where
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
struct StubWorker(TestReader);
impl ryo_language::TypedReader for StubWorker {
    fn visit(
        &mut self,
        visit: ryo_language::VisitRequest<'_>,
        symbols: &mut ryo_language::Symbols,
        consume: &mut impl ryo_language::NumberedConsumer,
    ) -> Result<(), ryo_language::WalkError> {
        std::mem::replace(&mut self.0, TestReader::Deliver(1)).visit(visit, symbols, consume)
    }
}
impl WholeFileOpeners for TestStub {
    type Instruments = Off;
    type Reader<'s> = StubWorker;
    fn open(&self, _: LanguageNumber) -> Self::Reader<'_> {
        StubWorker(TestReader::Deliver(1))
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
    type Openers = TestStub;
    type Stores = Store;
    type ScreeningPass = TestStub;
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

fn make_service_and_programs() -> (
    ScanService<
        TestEnv<
            impl PrefixServicePort,
            impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
            impl ryo_table::table::interface::TableServicePort,
            impl ryo_tree::trees::interface::TreesServicePort,
        >,
    >,
    Programs,
) {
    let stub = TestStub::default();
    let stores = Store::default();
    let trees = fake_store::trees(Off);
    let locate = trees.locate();
    let service = ScanService::new(ScanParts {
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
        openers: stub,
        dictionaries: ryo_symbols::factory::new(Off),
        table: fake_store::table(Off),
        trees,
        instruments: Off,
    });
    let dict_service = ryo_symbols::factory::new(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    let frozen = dict_service.freeze(dict);
    (
        service,
        ryo_programs::programs(frozen, absent, Vec::new(), Vec::new()),
    )
}

#[test]
fn scan_opens_only_demanded_language_groups_and_handles_layout_faults() {
    let (service, programs) = make_service_and_programs();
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
        ScanTarget {
            language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
            bindings: &places,
        },
        ScanTarget {
            language: FileLanguage::Unclaimed,
            bindings: &places,
        },
    ];
    let (hosts, paths) = ([], [SourcePath::from("project.manifest")]);
    let shared = service.share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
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
    let (observe, root, empty_projects) = (TestStub(false), RootPath::from("/repo".to_owned()), []);
    let (mut findings, mut sink) = (FileAnswers::default(), RecordingSink::default());
    let mut file = ScanFile {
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
        observe: &observe,
        project_tables: &empty_projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let r1 = service.scan(file, &mut scratch, &mut findings, &mut sink);
    r1.status.expect("no work");
    assert!(scratch.core_mut().expect("worker core").groups.is_empty());
    file.project = ProjectNotes::Wanted {
        manifest: ManifestRole::Manifest,
    };
    let r2 = service.scan(file, &mut scratch, &mut findings, &mut sink);
    r2.status.expect("manifest");
    let groups = &scratch.core_mut().expect("returned worker core").groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(
        groups.keys().next().expect("opened group").language,
        FileLanguage::Unclaimed
    );
    assert_eq!(sink.manifests.len(), 1_usize);
    check_worker_recovery(&service, file, &mut scratch, &mut findings, &mut sink);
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
    let r3 = service.scan(file, &mut scratch, &mut findings, &mut sink);
    assert!(matches!(r3.status, Err(ScanError::ProjectTables(_))));
    scratch.close();
}

fn check_worker_recovery<'s, T>(
    service: &'s ScanService<
        TestEnv<
            impl PrefixServicePort,
            impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
            impl ryo_table::table::interface::TableServicePort,
            T,
        >,
    >,
    file: ScanFile<'_, TestStub, TestStub>,
    scratch: &mut ScanScratch<'s, TestStore, T::Locate, TestStub, StubWorker, Off>,
    findings: &mut FileAnswers<TestStore>,
    sink: &mut RecordingSink,
) where
    T: ryo_tree::trees::interface::TreesServicePort,
{
    // Drive a real scan through the worker loan and an aborting language reader.
    scratch.workers.push(Some(StubWorker(TestReader::Abort)));
    let claimed = ScanFile {
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        ..file
    };
    let aborted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        service.scan(claimed, scratch, findings, sink)
    }));
    let _payload = aborted.expect_err("the language reader aborted");
    assert!(scratch.core_mut().is_some(), "returned worker core");
    assert!(matches!(
        scratch.workers.first(),
        Some(Some(StubWorker(TestReader::Deliver(1))))
    ));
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
