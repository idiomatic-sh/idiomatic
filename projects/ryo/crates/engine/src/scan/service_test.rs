//! End-to-end unit tests for `ScanService`, `ScanWorkers`, and `WorkerState`.
use super::interface::{
    CarryWriterServicePort, ScanPreparationServicePort as _, ScanSessionServicePort as _,
    WorkerStateServicePort as _,
};
use crate::project_tables::interface::{FileTablesServicePort, WitnessServicePort};
use crate::scan::concepts::{
    evaluation, file_inputs, file_relations, rule_eval, screening_pass, upfront_fill,
    word_projection,
};
use crate::screen::interface::{ScreenCleanupServicePort, ScreenSessionServicePort};
use ryo_language::connection::concepts::typed_reader::interface::VisitServicePort;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_programs::bind::types::BoundParts;
use ryo_programs::load::types::ProgramParts;
use ryo_symbols::lookup::types::TextCount;
#[path = "../../tests/support/scan_worker/builder.rs"]
pub(crate) mod scan_worker;
use super::concepts::file_lend::service_test::TestReader;
use crate::completeness::types::CompletenessParts;
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::project_tables::types::FileTablesRequest;
use crate::project_tables::types::ProjectFileRead;
use crate::project_tables::types::WitnessAvailability;
use crate::scan::concepts::file_visit::types::ScanScratch;
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use crate::scan::concepts::screening_pass::types::FileLend;
use crate::scan::concepts::screening_pass::types::ScreenedFile;
use crate::scan::errors::FileRefusal;
use crate::scan::errors::ScanError;
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::interface::ScanServicePort;
use crate::scan::types::BindingLayout;
use crate::scan::types::BindingPlace;
use crate::scan::types::CarrySource;
use crate::scan::types::CarryTable;
use crate::scan::types::CutFrontier;
use crate::scan::types::EnabledRule;
use crate::scan::types::EnabledRules;
use crate::scan::types::ExecutablePermission;
use crate::scan::types::FileAnswers;
use crate::scan::types::FileBytes;
use crate::scan::types::FileLanguage;
use crate::scan::types::FileRead;
use crate::scan::types::JobRules;
use crate::scan::types::ManifestRole;
use crate::scan::types::ProjectNotes;
use crate::scan::types::RequestPlace;
use crate::scan::types::RowKeeping;
use crate::scan::types::ScanBinding;
use crate::scan::types::ScanFile;
use crate::scan::types::ScanInputs;
use crate::scan::types::ScanLanguage;
use crate::scan::types::ScanLoad;
use crate::scan::types::ScanTarget;
use crate::scan::types::SelectionNumber;
use crate::scan::types::SyntaxGate;
use crate::screen::interface::ScreenFileServicePort;
use crate::screen::interface::ScreenServicePort as Screen;
use crate::screen::types::ScreenLanguage;
use crate::screen::types::ScreenRequirements;
use crate::screen::types::ScreenScratch;
use crate::screen::types::ScreenTarget;
use crate::screen::types::Screens;
use crate::screen::types::Verdict;
use crate::whole_file_openers::interface::WholeFileOpenersServicePort;
pub(crate) use fake_store::trees;
use fake_store::{LocalTable, NoCount, Store, TestReader as FakeStoreTestReader, TestTable};
pub(crate) use graph::{compare, relations, relations as catalog};
use instrumentation::{Instruments, Off};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use ryo_language::connection::concepts::typed_reader::interface::TypedReaderServicePort as TypedReader;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, StepNodes};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::BindEntry;
use ryo_programs::bind::types::BindRequest;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundRule;
use ryo_programs::bind::types::RuleReads;
use ryo_programs::load::types::LinkedLanguage;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{KindVocabulary, LanguageName};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::errors::TableError;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, RowNumber, ShapeColumn};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_read::interface::TableReadServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::BTreeMap;
use std::iter::Empty;
use std::marker::PhantomData;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
pub(crate) use workers::{dictionaries, runner};

#[path = "../../tests/support/tables/fake.rs"]
pub(crate) mod fake_store;
#[cfg(test)]
#[path = "../../tests/support/graph/builder.rs"]
pub(crate) mod graph;
#[path = "../../tests/support/prepare/builder.rs"]
mod prepare;
#[path = "../../tests/support/worker/builder.rs"]
pub(crate) mod workers;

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
struct StubScreen;
impl Screen for StubScreen {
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
    type Session<'a, F>
        = StubScreen
    where
        F: ScreenFileServicePort + 'a;
    type Cleanup<'a> = StubScreen;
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
        verdicts.fill(Verdict::Skip);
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
pub(super) struct RecordingSink {
    pub(super) manifests: Vec<(FileId, ManifestText)>,
    pub(super) carry_calls: usize,
    pub(super) carry_failure: Option<TableError>,
    pub(super) states: Vec<(BindingPlace, bool, bool)>,
}

pub(super) struct RecordingWriter<'a>(&'a mut RecordingSink);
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
    let trees = fake_store::trees(Off);
    let service = scan_worker::assemble(
        Off,
        stores,
        openers.clone(),
        stub,
        (StubScreen, StubScreen),
        scan_worker::Resources {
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

fn check<
    S: ScanServicePort<Instruments = Off, Store = TestStore, Host = TestStub, Project = TestStub>,
>(
    service: &S,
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
    let languages = [ScanLanguage {
        vocabulary: &language.vocabulary,
        linked: &language.linked,
        screen: &language.screen,
    }];
    let shared = S::Preparation::from((service, hosts.as_slice())).share(ScanInputs {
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
        S::Session::from((
            service,
            &[] as &[TestStub],
            &observe,
            &mut sink,
            &mut scratch
        ))
        .scan(file, &mut findings)
        .status,
        Ok(())
    );
    assert_eq!(scratch.opened_languages(), Vec::new());
    file.project = ProjectNotes::Wanted {
        manifest: ManifestRole::Manifest,
    };
    assert_eq!(
        S::Session::from((
            service,
            &[] as &[TestStub],
            &observe,
            &mut sink,
            &mut scratch
        ))
        .scan(file, &mut findings)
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
        Err(ScanError::ProjectTablesServicePort(FileRefusal::OverBudget))
    );
    scratch.close();
}

fn check_worker_recovery<'s, S>(
    service: &'s S,
    file: ScanFile<'_>,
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
    let aborted = std::panic::catch_unwind(AssertUnwindSafe(|| {
        S::Session::from((
            service,
            &[] as &[TestStub],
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
            .contains(&FileLanguage::Unclaimed)
    );
    let recovered = S::Session::from((
        service,
        &[] as &[TestStub],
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
pub(crate) fn symbols(
    kit: impl Instruments,
) -> impl ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort
+ Clone
+ Send
+ Sync {
    ryo_language::author::concepts::symbol_table::factory::new(graph::terms(kit.clone()), kit)
}
pub(crate) fn test_catalog()
-> impl ryo_operators::operator_catalog::interface::OperatorCatalogServicePort + Send + Sync {
    graph::operators(Off)
}
pub(crate) fn test_prepare() -> impl ryo_operators::prepare::interface::PrepareServicePort + Send {
    prepare::preparation(dictionaries(Off), Off)
}
pub(crate) fn lower_service(
    kit: impl Instruments,
) -> impl ryo_plan::lower::interface::LowerServicePort {
    graph::lower_with(
        kit.clone(),
        ryo_plan::lower::concepts::canonical::factory::new(kit.clone()),
        graph::passes(kit.clone()),
        graph::partition(kit),
    )
}
pub(crate) fn test_kernels() -> impl ryo_operators::kernels::interface::KernelsServicePort<Store> {
    kernels_with(dictionaries(Off))
}
pub(crate) fn kernels_with(
    dictionaries: impl InternServicePort<Instruments = Off>,
) -> impl ryo_operators::kernels::interface::KernelsServicePort<Store> {
    workers::kernels(dictionaries, Off)
}
pub(crate) fn worker<S: ryo_table::worker_tables::interface::WorkerTablesServicePort>(
    store: S,
) -> impl ryo_operators::run::interface::RunServicePort<S> {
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

struct TestLanguage {
    vocabulary: crate::scan::types::ScanVocabulary,
    linked: LinkedLanguage,
    screen: ScreenLanguage<'static>,
}
fn make_language() -> TestLanguage {
    let connection = crate::cross_file::concepts::population::service_test::test_connection();
    let linked = LinkedLanguage {
        vocabulary: KindVocabulary {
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
        words: SourceWords::Undeclared,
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
) -> V::Preparation<'a, 'p, H>
where
    V: crate::scan::concepts::file_visit::interface::FileVisitServicePort<St>,
    St: ryo_table::tables::interface::TablesServicePort,
    H: HostTablesServicePort,
{
    V::Preparation::from((visit, hosts))
}

pub(crate) fn evaluation_with<I: Instruments>(
    screen: impl Screen,
    kit: I,
) -> impl evaluation::interface::EvaluationServicePort<Store, I> {
    let symbols = ryo_language::author::concepts::symbol_table::factory::new(
        graph::terms(kit.clone()),
        kit.clone(),
    );
    let relations = file_relations::factory::new(
        dictionaries(kit.clone()),
        fake_store::table(kit.clone()),
        kit.clone(),
    );
    let inputs =
        file_inputs::factory::new(relations, trees(kit.clone()).lookup().clone(), kit.clone());
    let upfront = || upfront_fill::factory::new(inputs.clone(), kit.clone());
    let projection = || word_projection::factory::new(dictionaries(kit.clone()), kit.clone());
    let pass = screening_pass::factory::new(
        screen,
        symbols,
        projection(),
        upfront(),
        projection(),
        kit.clone(),
    );
    let nodes = rule_eval::factory::new(
        crate::answers::factory::new(kit.clone()),
        crate::completeness::factory::new(kit.clone()),
        graph::operators(kit.clone()),
        inputs.clone(),
        kit.clone(),
    );
    evaluation::factory::new(pass, nodes, upfront(), kit)
}
