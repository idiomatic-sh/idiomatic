//! End-to-end unit tests for `ScanService`, `ScanWorkers`, and `WorkerState`.
use self::scan_worker::Resources as ScanWorkerResources;
use super::interface::{
    CarryWriterServicePort, ScanPreparationServicePort as _, ScanSessionServicePort as _,
    WorkerStateServicePort as _,
};
use super::types::{
    BindingLayout, BindingPlace, CarrySource, CarryTable, CutFrontier, EnabledRule, EnabledRules,
    ExecutablePermission, FileAnswers, FileBytes, FileLanguage, FileRead, JobRules, ManifestRole,
    ProjectNotes, RequestPlace, ScanBinding, ScanFile, ScanInputs, ScanLanguage, ScanLoad,
    ScanTarget, ScanVocabulary, SelectionNumber, SyntaxGate,
};
use crate::answers::types::RowKeeping;
use crate::file_lend::service_test::TestReader;
use crate::file_visit::interface::FileVisitServicePort;
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::project_tables::interface::{
    FileTablesServicePort, ProjectTablesServicePort, WitnessServicePort,
};
use crate::project_tables::types::{FileTablesRequest, ProjectFileRead, WitnessAvailability};
use crate::scan::concepts::evaluation::interface::EvaluationServicePort;
use crate::scan::concepts::{
    crossing_origins, evaluation, file_inputs, file_relations, outcomes, rule_dispatch, rule_eval,
    screening_pass, upfront_fill, word_projection,
};
use crate::scan::errors::{FileRefusal, ScanError};
use crate::scan::interface::{CrossFileSinkServicePort, ScanServicePort};
use crate::screen::interface::{
    ScreenCleanupServicePort, ScreenFileServicePort, ScreenPreparationServicePort,
    ScreenServicePort as Screen, ScreenSessionServicePort,
};
use crate::screen::types::{
    ScreenLanguage, ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict,
};
use crate::whole_file_openers::interface::WholeFileOpenersServicePort;
use fake_store::{LocalTable, NoCount, Store, TestReader as FakeStoreTestReader, TestTable};
use instrumentation::{Instruments, Off};
use ryo_language::TokenDemand;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    Bytes, FilePath, FixedNames, ManifestName, ObservedEntries, ObservedEntryState,
    PrimaryFileRole, ProjectEntries, ProjectSearchScope, RootPath, SourcePath,
};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::{
    ManifestText, PerFileSupport, ProjectRequest, Resolved,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, NumberedConsumerServicePort as NumberedConsumer,
    TypedReaderServicePort as TypedReader, VisitServicePort,
};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort as NumberedReader, WalkEngineServicePort as WalkEngine,
};
use ryo_language::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::FillDemand;
use ryo_language::connection::types::{
    Coverage, FileRelation, LanguageBuild, LanguageConnection, LanguageNaming, NoteRequest,
    ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use ryo_operators::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::{HostedNumber, PreparedProgram, RuleOrdinal};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::TextCarriage;
use ryo_operators::scalar_bindings::interface::ScalarBindingsServicePort;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, StepNodes};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::{
    BindEntry, BindRequest, BoundEmit, BoundParts, BoundPrograms, BoundRule, RuleReads,
};
use ryo_programs::load::types::{LinkedLanguage, ProgramParts, Programs};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{KindVocabulary, LanguageName};
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount};
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, NameText, RowNumber, ShapeColumn,
};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::BTreeMap;
use std::iter::Empty;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(test)]
#[path = "../../tests/support/tables/fake.rs"]
pub(crate) mod fake_store;
#[cfg(test)]
#[path = "../../tests/support/graph/factory.rs"]
pub(crate) mod graph;
#[path = "../../tests/support/prepare/factory.rs"]
mod prepare;
#[path = "../../tests/support/scan_worker/factory.rs"]
pub(crate) mod scan_worker;
#[path = "../../tests/support/worker/factory.rs"]
pub(crate) mod workers;

/// Build a test trees service for scan unit tests.
pub(crate) fn trees<I>(kit: I) -> impl TreesServicePort
where
    I: Instruments,
{
    fake_store::trees(kit)
}

/// Build a comparison worker for unit tests.
pub(crate) fn compare<I>(
    kit: I,
) -> impl CompareServicePort
+ Send
+ Sync
+ Clone
+ EvaluationBindingServicePort
+ ScalarBindingsServicePort<Selection: ScalarSelectionServicePort + Clone + Send + Sync>
where
    I: Instruments,
{
    graph::compare(kit)
}

/// Build a test catalog relations service for scan unit tests.
pub(crate) fn relations<I>(kit: I) -> impl CatalogServicePort + Send + Sync
where
    I: Instruments + Clone,
{
    graph::relations(kit)
}

/// Build a test catalog service alias used by downstream scan and cross-file unit tests.
pub(crate) fn catalog<I>(kit: I) -> impl CatalogServicePort + Send + Sync
where
    I: Instruments + Clone,
{
    graph::relations(kit)
}

/// Build a test interning dictionary service for scan unit tests.
pub(crate) fn dictionaries<I>(kit: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments + Clone,
{
    workers::dictionaries(kit)
}

/// Build a test operator runner for one worker store share.
pub(crate) fn runner<S, I>(store: S, kit: I) -> impl RunServicePort<S>
where
    S: Tables,
    I: Instruments,
{
    workers::runner(store, kit)
}

type TestStore = Store;

const UNDECLARED: ProjectSearchScope = ProjectSearchScope::Undeclared;

#[derive(Clone, Copy, Default)]
struct TestStub(bool);

impl HostTablesServicePort for TestStub {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        Ok(std::iter::empty::<Empty<HostValue<'_>>>())
    }
}

impl<K: Instruments> ProjectTablesServicePort<K> for TestStub {
    fn reads_in_visit(&self) -> NoteRequest {
        NoteRequest::Unwanted
    }
    type Witness<'a, W>
        = TestStub
    where
        W: TableFill + 'a;
    type File<'a, O, W>
        = TestStub
    where
        O: FileProject + 'a,
        W: TableFill + 'a;
}
impl<T> From<(&TestStub, T)> for TestStub {
    fn from((stub, _): (&TestStub, T)) -> Self {
        *stub
    }
}
impl WitnessServicePort for TestStub {
    fn witness(
        self,
        _: Relation,
        _: SourcePath<'_>,
        _: FileId,
        _: &mut Dictionary,
    ) -> WitnessAvailability {
        WitnessAvailability::Unavailable
    }
}
impl FileTablesServicePort for TestStub {
    fn file_tables(self, _: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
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
pub(crate) struct NoopSourceWords;
impl SourceWordsServicePort for NoopSourceWords {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for slot in out.iter_mut().take(texts.len()) {
            *slot = WordForm::NotIdentifier;
        }
    }
}

struct StubScreen;
impl Screen for StubScreen {
    type Recorder = Off;
    fn instruments(&self) -> &Off {
        &Off
    }
    type Preparation<'a, W>
        = StubScreen
    where
        Self: 'a,
        W: SourceWordsServicePort + 'a;
    type Session<'a, F>
        = StubScreen
    where
        F: ScreenFileServicePort + 'a;
    type Cleanup<'a> = StubScreen;
}
impl<W> From<(&Self, &W)> for StubScreen {
    fn from(_: (&Self, &W)) -> Self {
        Self
    }
}
impl ScreenPreparationServicePort for StubScreen {
    fn prepare_screens(
        &self,
        _programs: &Programs,
        _requirements: &ScreenRequirements,
        _bound: &BoundPrograms,
        _admitted: &[RuleOrdinal],
        _target: ScreenTarget<'_>,
        _words: &mut Dictionary,
    ) -> Screens {
        Screens::empty()
    }
}
impl<F> From<(&Self, &F, &mut ScreenScratch)> for StubScreen {
    fn from(_: (&Self, &F, &mut ScreenScratch)) -> Self {
        Self
    }
}
impl From<(&Self, &mut ScreenScratch)> for StubScreen {
    fn from(_: (&Self, &mut ScreenScratch)) -> Self {
        Self
    }
}
impl ScreenSessionServicePort for StubScreen {
    fn contents(&mut self, _: &Screens, _: &[BindingNumber], verdicts: &mut [Verdict]) {
        verdicts.fill(Verdict::Run);
    }
    fn checks(&mut self, _: &Screens, _: &[BindingNumber], _: &mut [Verdict]) {}
}
impl ScreenCleanupServicePort for StubScreen {
    fn clear_ephemeral_words(&mut self, _: TextCount) {}
    fn end_file_and_shrink(&mut self) {}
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
        BoundPrograms::from(BoundParts {
            plan: PreparedProgram::default(),
            nodes: StepNodes::from(BTreeMap::new()),
            inputs: Vec::new(),
            bindings: entries,
        })
    }
}

struct StubWorker {
    reader: TestReader,
    deliveries: Arc<AtomicUsize>,
}
struct StubVisit<'a, C>(&'a mut StubWorker, &'a mut C);
impl<'a, C> From<(&'a mut StubWorker, &'a mut C)> for StubVisit<'a, C> {
    fn from((worker, consumer): (&'a mut StubWorker, &'a mut C)) -> Self {
        Self(worker, consumer)
    }
}
impl TypedReader for StubWorker {
    type Session<'a, C>
        = StubVisit<'a, C>
    where
        C: NumberedConsumer + 'a;
    fn release_tree(&mut self) {
        self.reader.release_tree();
    }
}
impl<C: NumberedConsumer> VisitServicePort for StubVisit<'_, C> {
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError> {
        let mut reader = std::mem::replace(&mut self.0.reader, TestReader::Deliver(1));
        <TestReader as TypedReader>::Session::from((&mut reader, &mut *self.1))
            .visit(visit, symbols)?;
        assert_eq!(self.0.deliveries.fetch_add(1, Ordering::Relaxed), 0);
        Ok(())
    }
}
#[derive(Clone, Default)]
struct AbortOpeners {
    opens: Arc<AtomicUsize>,
    deliveries: Arc<AtomicUsize>,
}
impl WholeFileOpenersServicePort for AbortOpeners {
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
pub(crate) struct RecordingSink {
    pub(crate) manifests: Vec<(FileId, ManifestText)>,
    pub(crate) carry_calls: usize,
    pub(crate) carry_failure: Option<TableError>,
    pub(crate) states: Vec<(BindingPlace, bool, bool)>,
}

pub(crate) struct RecordingWriter<'a>(&'a mut RecordingSink);
impl<'a, W> From<(&'a mut RecordingSink, W)> for RecordingWriter<'a> {
    fn from((sink, _): (&'a mut RecordingSink, W)) -> Self {
        Self(sink)
    }
}
impl CarryWriterServicePort<TestStore> for RecordingWriter<'_> {
    fn carry<'t>(
        self,
        _: CarrySource<'_>,
        _: FileId,
        _: impl IntoIterator<Item = CarryTable<'t, TestTable>>,
    ) -> Result<(), TableError>
    where
        TestTable: 't,
    {
        self.0.carry_calls += 1;
        match self.0.carry_failure.take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}
impl<K: Instruments> CrossFileSinkServicePort<TestStore, K> for RecordingSink {
    type Writer<'a, W>
        = RecordingWriter<'a>
    where
        W: WorkerWriteServicePort<Store = TestStore> + 'a;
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
#[test]
fn scan_opens_only_demanded_language_groups_and_handles_layout_faults() {
    let openers = AbortOpeners::default();
    let stub = TestStub::default();
    let stores = Store::default();
    let trees = trees(Off);
    let service = scan_worker::new(
        Off,
        stores,
        openers.clone(),
        stub,
        (StubScreen, StubScreen),
        ScanWorkerResources {
            dictionaries: dictionaries(Off),
            table: fake_store::table(Off),
            trees,
        },
        worker,
    );
    check(&service);
    assert_eq!(openers.opens.load(Ordering::Relaxed), 1);
    assert_eq!(openers.deliveries.load(Ordering::Relaxed), 1);
}

static FALLBACK_WORDS: NoopSourceWords = NoopSourceWords;

fn check<S>(service: &S)
where
    S: ScanServicePort<Instruments = Off, Store = TestStore, Host = TestStub, Project = TestStub>,
{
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
    let languages = [ScanLanguage {
        vocabulary: &language.vocabulary,
        linked: &language.linked,
        screen: &language.screen,
    }];
    let shared =
        S::Preparation::from((service, hosts.as_slice(), &[], &FALLBACK_WORDS)).share(ScanInputs {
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
    assert_eq!(
        scratch.open_counters().requirement_bindings,
        Count::from(2_usize)
    );
    let (observe, root) = (TestStub(false), RootPath::from("/repo".to_owned()));
    let (mut findings, mut sink) = (FileAnswers::default(), RecordingSink::default());
    let mut file = test_file(&root);
    assert_eq!(
        S::Session::from((service, [].as_slice(), &observe, &mut sink, &mut scratch))
            .scan(file, &mut findings)
            .status,
        Ok(())
    );
    assert_eq!(scratch.opened_languages().0, Vec::new());
    file.project = ProjectNotes::Wanted {
        manifest: ManifestRole::Manifest,
    };
    assert_eq!(
        S::Session::from((service, [].as_slice(), &observe, &mut sink, &mut scratch))
            .scan(file, &mut findings)
            .status,
        Ok(())
    );
    assert_eq!(scratch.opened_languages().0, vec![FileLanguage::Unclaimed]);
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

    assert_eq!(
        S::Session::from((
            service,
            failing.as_slice(),
            &observe,
            &mut sink,
            &mut scratch
        ))
        .scan(file, &mut findings)
        .status,
        Err(ScanError::ProjectTables(FileRefusal::OverBudget))
    );
    scratch.close();
}

fn check_worker_recovery<'s, S>(
    service: &'s S,
    file: ScanFile<'_>,
    scratch: &mut S::Scratch<'s>,
    findings: &mut FileAnswers<<TestStore as Tables>::Answers>,
    sink: &mut RecordingSink,
) where
    S: ScanServicePort<Store = TestStore, Host = TestStub, Project = TestStub, Instruments = Off>,
{
    let claimed = ScanFile {
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        ..file
    };
    let aborted = std::panic::catch_unwind(AssertUnwindSafe(|| {
        S::Session::from((
            service,
            [].as_slice(),
            &TestStub(false),
            &mut *sink,
            &mut *scratch,
        ))
        .scan(claimed, findings)
    }));
    let payload = aborted.expect_err("the language reader aborted");
    assert!(matches!(
        payload.downcast_ref::<TestReader>(),
        Some(TestReader::Abort)
    ));
    assert!(
        scratch
            .opened_languages()
            .0
            .contains(&FileLanguage::Unclaimed)
    );
    let recovered = S::Session::from((
        service,
        [].as_slice(),
        &TestStub(false),
        &mut *sink,
        &mut *scratch,
    ))
    .scan(claimed, findings);
    recovered
        .status
        .expect("the same claimed file succeeds on retry");
    assert_eq!(sink.manifests.len(), 2_usize);
}

/// Bind the supplied instrument to the vocabulary and its lookup services.
pub(crate) fn symbols(kit: impl Instruments) -> impl SymbolTableServicePort + Clone + Send + Sync {
    ryo_language::author::concepts::symbol_table::factory::new(graph::terms(kit.clone()), kit)
}
pub(crate) fn test_catalog() -> impl OperatorCatalogServicePort + Send + Sync {
    graph::operators(Off)
}
pub(crate) fn test_prepare() -> impl PrepareServicePort + Send {
    prepare::preparation(dictionaries(Off), Off)
}
pub(crate) fn lower_service(kit: impl Instruments) -> impl LowerServicePort {
    graph::lower_with(
        kit.clone(),
        ryo_plan::lower::concepts::canonical::factory::new(kit.clone()),
        graph::passes(kit.clone()),
        graph::partition(kit),
    )
}
pub(crate) fn worker<S>(store: S) -> impl RunServicePort<S>
where
    S: Tables,
{
    runner(store, Off)
}
#[test]
fn scan_fixture_borrows_ordered_rows_from_a_single_posting_list() {
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("value".to_owned()),
        kind: CellKind::Number,
    }]);
    let words = [9, 0, 9, u64::MAX, 9, 0].map(CellWord::from);
    let table = LocalTable::new(
        shape,
        words.len(),
        Store::written_contents(vec![words.to_vec()]),
        NoCount,
    );
    let reader = FakeStoreTestReader::local(&table, false);
    let rows = |key| reader.rows_of(0.into(), CellWord::from(key)).0;
    let nine = rows(9_u64);
    assert_eq!(nine, [0, 2, 4].map(RowNumber::from));
    assert_eq!(rows(0), [1, 5].map(RowNumber::from));
    assert_eq!(rows(u64::MAX), [RowNumber::from(3)]);
    assert_eq!(rows(8), &[]);
    assert_eq!(reader.rows_of(1.into(), 9.into()).0, &[]);
    assert!(std::ptr::eq(nine, rows(9)));
}

pub(crate) struct PanicOnPerFileProjectEngine;

impl ProjectEngine for PanicOnPerFileProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoManifests)
    }

    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
        panic!("file_entries must not be called when per_file_support is Unsupported");
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        panic!("file_rows must not be called when per_file_support is Unsupported");
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

pub(crate) struct DummyWalkEngine;
pub(crate) enum UnusedReader {}
impl NumberedReader for UnusedReader {
    fn release_tree(&mut self) {
        match *self {}
    }
    type Session<'a, C: NumberedConsumerServicePort + 'a> = Self;
}
impl<C> From<(&mut UnusedReader, &mut C)> for UnusedReader {
    fn from((reader, _): (&mut UnusedReader, &mut C)) -> Self {
        match *reader {}
    }
}
impl VisitServicePort for UnusedReader {
    fn visit(&mut self, _visit: VisitRequest<'_>, _symbols: &mut Symbols) -> Result<(), WalkError> {
        match *self {}
    }
}

impl WalkEngine for DummyWalkEngine {
    fn capabilities(&self) -> OptionalCapabilities {
        OptionalCapabilities::default()
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("")
    }

    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn kind_count(&self) -> Count {
        Count::from(0_usize)
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    type Reader<'a> = UnusedReader;
    fn open(&self) -> Self::Reader<'_> {
        panic!("open unused in per-file support test");
    }

    fn fill_demand(&self, _: Relation) -> FillDemand {
        FillDemand::Unwanted
    }
    fn node_id_demand(&self) -> TokenDemand {
        TokenDemand::NodesOnly
    }
    fn projections(&self) -> &'static [Relation] {
        &[]
    }

    fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Declines
    }

    fn render_support(&self) -> RenderSupport {
        RenderSupport::Unsupported
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }

    fn spells(&self, _kind: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
            kinds: WalkKinds(Vec::new()),
            fields: FieldNames(Vec::new()),
            fixed: FixedNames(Vec::new()),
        }
    }
}

pub(crate) fn test_connection() -> LanguageConnection<DummyWalkEngine, PanicOnPerFileProjectEngine>
{
    ryo_language::connection::factory::new(DummyWalkEngine, PanicOnPerFileProjectEngine, Off)
        .connect(
            LanguageName::from("unsupported-lang".to_owned()),
            LanguageBuild::from("0.1.0".to_owned()),
        )
}

struct TestLanguage {
    vocabulary: ScanVocabulary,
    linked: LinkedLanguage,
    screen: ScreenLanguage<'static>,
}
fn make_language() -> TestLanguage {
    let connection = test_connection();
    let linked = LinkedLanguage {
        vocabulary: KindVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            language: LanguageName::from("unsupported-lang".to_owned()),
            kinds: Vec::new(),
            fields: Vec::new(),
            fixed: Vec::new(),
        },
        supplies: Vec::new(),
        declares: Vec::new(),
    };
    let screen = ScreenLanguage {
        language: LanguageNumber::from(0_u32),
        kinds: &[],
        fields: &[],
        word_columns: &[],
        relations: &[],
    };

    TestLanguage {
        vocabulary: graph::vocabulary(&connection, Off),
        linked,
        screen,
    }
}

fn test_programs() -> Programs {
    let dict_service = dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    let frozen = dict_service.freeze(dict);
    Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: vec![],
        rules: vec![],
    })
}

fn test_file(root: &RootPath) -> ScanFile<'_> {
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
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root,
    }
}

pub(crate) fn prepare_visit<'a, 'p, V, St, H>(
    visit: &'a V,
    hosts: &'p [H],
) -> V::Preparation<'a, 'p, H, NoopSourceWords>
where
    V: FileVisitServicePort<St>,
    St: TablesServicePort,
    H: HostTablesServicePort + 'p,
{
    static FALLBACK: NoopSourceWords = NoopSourceWords;
    V::Preparation::from((visit, hosts, &[], &FALLBACK))
}

pub(crate) fn evaluation_with<I>(
    screen: impl Screen,
    kit: I,
) -> impl EvaluationServicePort<Store, I>
where
    I: Instruments,
{
    let symbols = ryo_language::author::concepts::symbol_table::factory::new(
        graph::terms(kit.clone()),
        kit.clone(),
    );
    let relations = file_relations::factory::new(
        dictionaries(kit.clone()),
        fake_store::table(kit.clone()),
        kit.clone(),
    );
    let inputs = file_inputs::factory::new(
        relations,
        trees(kit.clone()).lookup().clone(),
        crate::demand::factory::new(kit.clone()),
        kit.clone(),
    );
    let upfront = || upfront_fill::factory::new(inputs.clone(), kit.clone());
    let projection = || word_projection::factory::new(dictionaries(kit.clone()), kit.clone());
    let pass = screening_pass::factory::new(screen, symbols, projection(), upfront(), kit.clone());
    let nodes = rule_eval::factory::new(
        crate::answers::factory::new(kit.clone()),
        crate::completeness::factory::new(kit.clone()),
        graph::operators(kit.clone()),
        inputs.clone(),
        kit.clone(),
    );
    let frontiers = outcomes::factory::new(kit.clone());
    let origins = crossing_origins::factory::new(kit.clone());
    let dispatch = rule_dispatch::factory::new(nodes, frontiers, origins, kit.clone());
    evaluation::factory::new(pass, dispatch, upfront(), kit)
}
