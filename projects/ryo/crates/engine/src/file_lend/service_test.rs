//! Unit tests for `FileLendService::visit_with_reader` and live note demand.
use super::interface::{FileLendServicePort, NoLendServicePort as _, ReaderLendServicePort as _};

use crate::answers::types::RowKeeping;
use crate::file_visit::interface::{
    FilePreparationServicePort as _, FileVisitServicePort, LanguageGroupsServicePort as _,
};
use crate::file_visit::types::GroupPreparation;
use crate::file_visit::types::{FileDemand, FilePreparation, ScanScratch, VocabularyResources};
use crate::host_tables::interface::HostTablesServicePort;
use crate::host_tables::types::HostValue;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::project_tables::interface::{FileTablesServicePort, WitnessServicePort};
use crate::project_tables::types::FileTablesRequest;
use crate::project_tables::types::ProjectFileRead;
use crate::project_tables::types::WitnessAvailability;
use crate::scan::concepts::evaluation::interface::{
    EvaluationServicePort, EvaluationSessionServicePort,
};
use crate::scan::concepts::rule_dispatch::interface::RuleDispatchServicePort;
use crate::scan::concepts::rule_eval::types::LentFileLoan;
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::scan::errors::{FileRefusal, ScanError};
use crate::scan::interface::{CarryWriterServicePort, CrossFileSinkServicePort};
use crate::scan::service_test::fake_store::Store;
use crate::scan::service_test::{fake_store, workers};
use crate::scan::types::BindingPlace;
use crate::scan::types::CarrySource;
use crate::scan::types::CarryTable;
use crate::scan::types::CutFrontier;
use crate::scan::types::FileAnswers;
use crate::scan::types::RuleAnswer;
use crate::scan::types::RuleOutcome;
use crate::scan::types::ScanCounters;
use crate::scan::types::ScanResult;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, JobRules, ProjectNotes, RequestPlace, ScanBinding, ScanFile, ScanInputs, ScanLoad,
    ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::{
    ScreenCleanupServicePort, ScreenFileServicePort, ScreenPreparationServicePort,
    ScreenServicePort as Screen, ScreenSessionServicePort,
};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::{Instruments, Off};
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::SyntaxCompleteness;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort, NamedFillServicePort,
};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use ryo_language::connection::concepts::typed_reader::interface::TypedReaderServicePort as TypedReader;
use ryo_language::connection::concepts::typed_reader::interface::{
    ConsumeServicePort as _, VisitServicePort,
};
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FileCompleteness;
use ryo_language::connection::types::FillCompleteness;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NamedRequest;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_operators::prepare::types::Demand;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::render_rows::types::RenderOutcome;
use ryo_operators::render_rows::types::RenderRequest;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, StepNodes};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::BindEntry;
use ryo_programs::bind::types::BindRequest;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::bind::types::BoundParts;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::bind::types::BoundRule;
use ryo_programs::bind::types::RuleReads;
use ryo_programs::load::types::ProgramParts;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::interface::TermsServicePort;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextCount;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{Count, NameText};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::BTreeMap;
use std::iter::Empty;
use std::panic::AssertUnwindSafe;
use std::path::Path;

type TestStore = Store;

#[derive(Default)]
struct NoopSink;

struct NoopCarryWriter;

impl<W> From<(&mut NoopSink, W)> for NoopCarryWriter {
    fn from(_: (&mut NoopSink, W)) -> Self {
        Self
    }
}

impl<S: Tables> CarryWriterServicePort<S> for NoopCarryWriter {
    fn carry<'t>(
        self,
        _: CarrySource<'_>,
        _: FileId,
        _: impl IntoIterator<Item = CarryTable<'t, S::Table>>,
    ) -> Result<(), TableError>
    where
        S::Table: 't,
    {
        Ok(())
    }
}

impl<S: Tables, I: Instruments> CrossFileSinkServicePort<S, I> for NoopSink {
    type Writer<'a, W>
        = NoopCarryWriter
    where
        Self: 'a,
        W: WorkerWriteServicePort<Store = S> + 'a;

    fn frontier(&mut self, _: FileId, _: BindingPlace, _: RequestPlace, _: CutFrontier<'_>) {}

    fn notes(&mut self, _: FileId, _: LanguageNumber, _: Bytes) {}

    fn manifest(&mut self, _: FileId, _: ManifestText) {}
}

fn test_terms(kit: impl Instruments) -> impl TermsServicePort + Send + Sync + Clone {
    ryo_relations::terms::factory::new(
        kit.clone(),
        ryo_relations::terms::collections::vocabularies::declaration_kind::factory::new(
            kit.clone(),
        ),
        ryo_relations::terms::collections::vocabularies::parameter_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::value_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::mapping_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_origin::factory::new(kit),
    )
}

fn test_relations(kit: impl Instruments) -> impl CatalogServicePort + Send + Sync {
    let description = ryo_relations::description::factory::new(kit.clone());
    let terms = test_terms(kit.clone());
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let writer = ryo_relations::row_writer::factory::new(kit.clone());
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), kit.clone());
    ryo_relations::factory::new(description, terms, cells, writer, form, kit)
}

fn test_symbols(kit: impl Instruments) -> impl SymbolTable + Clone + Send + Sync {
    ryo_language::author::concepts::symbol_table::factory::new(test_terms(kit.clone()), kit)
}

fn test_worker<S>(store: S) -> impl RunServicePort<S>
where
    S: Tables,
{
    workers::runner(store, Off)
}

struct EmptyHost;
impl HostTablesServicePort for EmptyHost {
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

struct StubProject {
    wants_notes: NoteRequest,
}
impl<K: Instruments> ProjectTablesServicePort<K> for StubProject {
    fn reads_in_visit(&self) -> NoteRequest {
        self.wants_notes
    }
    type Witness<'a, W>
        = EmptyHost
    where
        W: TableFill + 'a;
    type File<'a, O, W>
        = EmptyHost
    where
        O: FileProject + 'a,
        W: TableFill + 'a;
}
impl<T> From<(&StubProject, T)> for EmptyHost {
    fn from(_: (&StubProject, T)) -> Self {
        Self
    }
}
impl WitnessServicePort for EmptyHost {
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
impl FileTablesServicePort for EmptyHost {
    fn file_tables(self, _: FileTablesRequest<'_>) -> Result<ProjectFileRead, FileRefusal> {
        Ok(ProjectFileRead::default())
    }
}
struct StubObserve(ProjectSearchScope);
impl FileProject for StubObserve {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

struct StubBind;
impl BindServicePort for StubBind {
    fn bind(
        &self,
        _programs: &Programs,
        request: BindRequest<'_>,
        _words: &mut Dictionary,
    ) -> BoundPrograms {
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

struct NoopSourceWords;
impl SourceWordsServicePort for NoopSourceWords {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out.iter_mut()) {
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
        verdicts.fill(Verdict::Skip);
    }
    fn checks(&mut self, _: &Screens, _: &[BindingNumber], _: &mut [Verdict]) {}
}
impl ScreenCleanupServicePort for StubScreen {
    fn clear_ephemeral_words(&mut self, _: TextCount) {}
    fn end_file_and_shrink(&mut self) {}
}
fn empty_programs() -> Programs {
    let dict_service = workers::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    Programs::from(ProgramParts {
        symbols: dict_service.freeze(dict),
        absent,
        catalogs: Vec::new(),
        rules: Vec::new(),
    })
}

fn make_scan_file<'a>(enabled: &'a [EnabledRule], root: &'a RootPath) -> ScanFile<'a> {
    ScanFile {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"x"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: enabled,
        },
        naming: LanguageNaming::Detected,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root,
    }
}

/// One append per delivery makes duplicates and rollback visible.
struct Append<P, D, U> {
    pass: P,
    dispatch: D,
    upfront: U,
}
struct AppendSession;
impl<P, D, U, B, X, Pr, O, F> From<(&Append<P, D, U>, B, X, &[Pr], &O, LentFileLoan<'_, F>)>
    for AppendSession
where
    F: FactSource,
{
    fn from(
        (_owner, _worker, _sink, _projects, _observe, lent): (
            &Append<P, D, U>,
            B,
            X,
            &[Pr],
            &O,
            LentFileLoan<'_, F>,
        ),
    ) -> Self {
        if let LentFileLoan::Lent(model) = lent {
            assert_eq!(model.facts.fills_are_complete(), FillCompleteness::Complete);
        }
        Self
    }
}
impl<P, D, U> EvaluationServicePort<TestStore, Off> for Append<P, D, U>
where
    P: ScreeningPassServicePort<Off>,
    D: RuleDispatchServicePort<TestStore> + Send + Sync,
    U: UpfrontFillServicePort + Send + Sync,
{
    type Pass = P;
    type Dispatch = D;
    type Upfront = U;
    fn pass(&self) -> &P {
        &self.pass
    }
    fn dispatch(&self) -> &D {
        &self.dispatch
    }
    fn upfront(&self) -> &U {
        &self.upfront
    }
    fn instruments(&self) -> &Off {
        &Off
    }
    type Session<'a, 's, 'f, L, X, Exec, Pr, O, F>
        = AppendSession
    where
        'a: 'a,
        's: 'a,
        'f: 'a,
        Self: 'a,
        L: LocateServicePort + 'a,
        X: CrossFileSinkServicePort<TestStore, Off> + 'a,
        Pr: ProjectTablesServicePort<Off> + 'a,
        O: FileProject + 'a,
        Exec: RunServicePort<TestStore> + 'a,
        F: FactSource + 'f;
}
impl EvaluationSessionServicePort<<TestStore as Tables>::Answers> for AppendSession {
    fn evaluate_file_body(
        self,
        file: &ScanFile<'_>,
        _: &FileDemand,
        findings: &mut FileAnswers<<TestStore as Tables>::Answers>,
    ) -> ScanResult {
        for entry in file.rules.rules {
            findings.rules.push(RuleOutcome {
                binding: entry.binding,
                answer: RuleAnswer::Empty {
                    partial: Vec::new(),
                },
            });
        }
        ScanResult {
            counters: ScanCounters::default(),
            status: Ok(()),
        }
    }
}
fn make_test_lend_svc() -> impl FileLendServicePort<TestStore, Off> {
    let trees = fake_store::trees(Off);
    let hosts = crate::scan::concepts::file_relations::factory::new(
        workers::dictionaries(Off),
        fake_store::table(Off),
        Off,
    );
    let inputs = crate::scan::concepts::file_inputs::factory::new(
        hosts.clone(),
        trees.lookup().clone(),
        crate::demand::factory::new(Off),
        Off,
    );
    let upfront = crate::scan::concepts::upfront_fill::factory::new(inputs.clone(), Off);
    let pass = crate::scan::concepts::screening_pass::factory::new(
        StubScreen,
        test_symbols(Off),
        crate::scan::concepts::word_projection::factory::new(workers::dictionaries(Off), Off),
        upfront.clone(),
        Off,
    );
    let eval_nodes = crate::scan::concepts::rule_eval::factory::new(
        crate::answers::factory::new(Off),
        crate::completeness::factory::new(Off),
        crate::scan::service_test::graph::operators(Off),
        inputs,
        Off,
    );
    let dispatch = crate::scan::concepts::rule_dispatch::factory::new(
        eval_nodes,
        crate::scan::concepts::outcomes::factory::new(Off),
        crate::scan::concepts::crossing_origins::factory::new(Off),
        Off,
    );
    super::factory::new(
        Append {
            pass,
            dispatch,
            upfront,
        },
        crate::scan::concepts::fact_access::factory::new(Off),
        test_symbols(Off),
        Off,
    )
}
fn make_test_visit_svc() -> impl FileVisitServicePort<Store> {
    let trees = fake_store::trees(Off);
    let hosts = crate::scan::concepts::file_relations::factory::new(
        workers::dictionaries(Off),
        fake_store::table(Off),
        Off,
    );
    let words = crate::scan::concepts::file_inputs::factory::new(
        hosts.clone(),
        trees.lookup().clone(),
        crate::demand::factory::new(Off),
        Off,
    );
    let groups = GroupPreparation {
        catalog: crate::scan::concepts::catalog_snapshot::factory::new(test_relations(Off), Off),
        upfront: crate::scan::concepts::upfront_fill::factory::new(words, Off),
        registrar: crate::scan::concepts::crossing_origins::factory::new(Off),
    };
    crate::file_visit::factory::new(
        FilePreparation {
            stores: Store::default(),
            bind: StubBind,
            prepare_screens: StubScreen,
        },
        trees.locate(),
        groups,
        VocabularyResources {
            terms: test_terms(Off),
            dictionaries: workers::dictionaries(Off),
            table: fake_store::table(Off),
        },
        hosts,
        test_worker,
        Off,
    )
}
static FALLBACK_WORDS: NoopSourceWords = NoopSourceWords;

fn with_visit<V>(
    visit: &V,
    run: impl FnOnce(
        ScanFile<'_>,
        &mut ScanScratch<'_, TestStore, V::Locate, (), Off, V::Worker>,
        (&[StubProject], &StubObserve),
    ),
) where
    V: FileVisitServicePort<Store>,
{
    let programs = empty_programs();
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
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &places,
    }];
    let (hosts, paths) = ([EmptyHost; 0], [SourcePath::from("a.src")]);
    let shared = V::Preparation::from((visit, hosts.as_slice(), &[], &FALLBACK_WORDS))
        .share_with_hosts(ScanInputs {
            loads: &loads,
            bindings: &bindings,
            languages: &[],
            targets: &targets,
            paths: &paths,
        });
    let mut core = visit.open_core_with_hosts(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    V::LanguageOpener::from((visit, &mut core))
        .ensure_language_groups_opened(FileLanguage::Unclaimed);
    let open_counters = core.open_counters;
    let mut scratch = ScanScratch::from_parts(Some(core), open_counters, Vec::new(), Off);
    let (observe, root) = (
        StubObserve(ProjectSearchScope::Undeclared),
        RootPath::from("/repo".to_owned()),
    );
    let projects = [StubProject {
        wants_notes: NoteRequest::Wanted,
    }];
    let enabled = [EnabledRule {
        binding: places[0],
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let file = make_scan_file(&enabled, &root);
    run(file, &mut scratch, (&projects, &observe));
}

#[test]
fn unavailable_worker_refuses_visit_without_touching_loaned_symbols() {
    with_visit(&make_test_visit_svc(), |file, scratch, policies| {
        let lend_svc = make_test_lend_svc();
        let mut findings = FileAnswers::default();
        let mut sink = NoopSink;
        // Refusing a visit without the core must not discard the retained symbol table.
        let core = scratch.core.as_mut().expect("worker core");
        let empty = ByteSlice::from(&b""[..]);
        let marker = NameText::from("retained");
        let symbol =
            SymbolTable::intern_derived(&test_symbols(Off), &mut core.visit_symbols, empty, marker);
        let loan = Option::take(&mut scratch.core);
        let missing = visit_test_reader(
            policies,
            &lend_svc,
            file,
            scratch,
            &mut findings,
            &mut sink,
            &mut TestReader::Abort,
        );
        assert!(matches!(missing.status, Err(ScanError::NotDelivered)));
        assert!(scratch.core.is_none());
        scratch.core = loan;
        let retained = scratch.core.as_mut().expect("worker core");
        assert_eq!(
            SymbolTable::text_of(&test_symbols(Off), &retained.visit_symbols, empty, symbol),
            SymbolText::Text(marker),
        );
    });
}

#[test]
fn reader_unwind_clears_and_reuses_the_worker_symbol_arena() {
    with_visit(&make_test_visit_svc(), |file, scratch, policies| {
        let service = make_test_lend_svc();
        let mut findings = FileAnswers::default();
        let mut sink = NoopSink;
        let empty = ByteSlice::from(&b""[..]);
        let table = test_symbols(Off);
        let address = |symbols: &Symbols, symbol| match table.text_of(symbols, empty, symbol) {
            SymbolText::Text(text) => Some(<&str>::from(text).as_ptr()),
            SymbolText::NoBytes | SymbolText::NotUtf8 => None,
        };

        // A short spelling on retry must fit the worker's existing derived-byte allocation.
        let symbols = &mut scratch.core.as_mut().expect("worker core").visit_symbols;
        let spelling = "retained".repeat(64);
        let first = table.intern_derived(symbols, empty, NameText::from(spelling.as_str()));
        let retained = address(symbols, first).expect("stored spelling");
        let aborted = std::panic::catch_unwind(AssertUnwindSafe(|| {
            visit_test_reader(
                policies,
                &service,
                file,
                scratch,
                &mut findings,
                &mut sink,
                &mut TestReader::Abort,
            )
        }));
        let payload = aborted.expect_err("reader unwinds during the visit");
        assert!(matches!(
            payload.downcast_ref::<TestReader>(),
            Some(TestReader::Abort)
        ));

        let returned = &mut scratch
            .core
            .as_mut()
            .expect("returned worker core")
            .visit_symbols;
        assert_eq!(table.text_of(returned, empty, first), SymbolText::NoBytes);
        let next = table.intern_derived(returned, empty, NameText::from("next"));
        assert_eq!(address(returned, next), Some(retained));
    });
}

#[test]
fn visit_with_reader_reports_not_delivered_walk_error_and_effective_notes() {
    with_visit(&make_test_visit_svc(), |file, scratch, policies| {
        let lend_svc = make_test_lend_svc();
        let mut findings = FileAnswers::default();
        let mut sink = NoopSink;
        let observed = visit_test_reader(
            policies,
            &lend_svc,
            file,
            scratch,
            &mut findings,
            &mut sink,
            &mut TestReader::CheckNotes(NoteRequest::Wanted),
        );
        assert!(matches!(observed.status, Err(ScanError::NotDelivered)));
        let mut read =
            |mut reader: TestReader, output: &mut FileAnswers<<TestStore as Tables>::Answers>| {
                visit_test_reader(
                    policies,
                    &lend_svc,
                    file,
                    scratch,
                    output,
                    &mut sink,
                    &mut reader,
                )
                .status
            };
        for count in [0, 2] {
            assert!(matches!(
                read(TestReader::Deliver(count), &mut findings),
                Err(ScanError::NotDelivered)
            ));
        }
        assert!(matches!(
            read(TestReader::Fail, &mut findings),
            Err(ScanError::Walk(WalkError::Unsupported))
        ));
        assert!(findings.rules.is_empty());
        let aborted =
            std::panic::catch_unwind(AssertUnwindSafe(|| read(TestReader::Abort, &mut findings)));
        let payload = aborted.expect_err("reader unwinds during the visit");
        assert!(matches!(
            payload.downcast_ref::<TestReader>(),
            Some(TestReader::Abort)
        ));
        read(TestReader::Deliver(1), &mut findings)
            .expect("the same worker can deliver the next file after an aborted visit");
        assert_eq!(findings.rules.len(), 1);
    });
}

#[test]
fn walk_error_after_delivery_preserves_prior_findings_and_allows_worker_reuse() {
    with_visit(&make_test_visit_svc(), |file, scratch, policies| {
        let service = make_test_lend_svc();
        let mut sink = NoopSink;
        let prior = BindingPlace(Count::from(1_usize));
        let mut findings = FileAnswers::default();
        findings.rules.push(RuleOutcome {
            binding: prior,
            answer: RuleAnswer::Empty {
                partial: Vec::new(),
            },
        });
        let mut read =
            |mut reader: TestReader, output: &mut FileAnswers<<TestStore as Tables>::Answers>| {
                visit_test_reader(
                    policies,
                    &service,
                    file,
                    scratch,
                    output,
                    &mut sink,
                    &mut reader,
                )
                .status
            };

        assert!(matches!(
            read(TestReader::FailAfterDelivery, &mut findings),
            Err(ScanError::Walk(WalkError::Library))
        ));
        assert!(matches!(findings.rules.as_slice(), [kept] if kept.binding == prior));

        read(TestReader::Deliver(1), &mut findings)
            .expect("the same worker can deliver the next file after a late walk error");
        assert!(matches!(
            findings.rules.as_slice(),
            [kept, next] if kept.binding == prior && next.binding == BindingPlace(Count::from(0_usize))
        ));
    });
}

fn visit_test_reader<R, L, S, Exec>(
    policies: (&[StubProject], &StubObserve),
    lend_svc: &S,
    file: ScanFile<'_>,
    scratch: &mut ScanScratch<'_, TestStore, L, (), Off, Exec>,
    findings: &mut FileAnswers<<TestStore as Tables>::Answers>,
    sink: &mut NoopSink,
    reader: &mut R,
) -> ScanResult
where
    S: FileLendServicePort<TestStore, Off>,
    Exec: RunServicePort<TestStore>,
    R: TypedReader,
    L: LocateServicePort,
{
    let demand = FileDemand::default();
    S::Visit::from((lend_svc, scratch, sink, reader, policies.0, policies.1))
        .visit_with_reader(&file, &demand, findings)
}
struct DummyFacts;
impl<T: TableFill> From<(&mut Self, &mut T)> for DummyFacts {
    fn from(_: (&mut Self, &mut T)) -> Self {
        Self
    }
}
impl<T: TableFill> From<(&mut Self, &mut [&mut T])> for DummyFacts {
    fn from(_: (&mut Self, &mut [&mut T])) -> Self {
        Self
    }
}
impl CatalogFillServicePort for DummyFacts {
    fn fill(self, _: Relation, _: &Demand, _: &mut Dictionary) -> FactAnswer {
        FactAnswer::Answered(FillExtent::Whole)
    }
}
impl NamedFillServicePort for DummyFacts {
    fn named(
        self,
        _: NamedRequest<'_, '_>,
    ) -> ryo_language::connection::concepts::facts::types::NamedFillOutcomes {
        ryo_language::connection::concepts::facts::types::NamedFillOutcomes::default()
    }
}
impl FactSource for DummyFacts {
    type Fill<'a, T>
        = DummyFacts
    where
        T: TableFill + 'a;
    type Named<'a, 'b, T>
        = DummyFacts
    where
        'b: 'a,
        T: TableFill + 'b;
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn notes(&mut self, _tree: &FileColumns, _source: ByteSlice<'_>, _out: &mut Bytes) {}
    fn render(
        &mut self,
        _request: RenderRequest<'_>,
        _words: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

pub(crate) enum TestReader {
    Abort,
    Fail,
    FailAfterDelivery,
    CheckNotes(NoteRequest),
    Deliver(usize),
}

pub(crate) struct TestVisit<'a, C>(&'a mut TestReader, &'a mut C);
impl<'a, C> From<(&'a mut TestReader, &'a mut C)> for TestVisit<'a, C> {
    fn from((reader, consumer): (&'a mut TestReader, &'a mut C)) -> Self {
        Self(reader, consumer)
    }
}
impl TypedReader for TestReader {
    fn release_tree(&mut self) {}
    type Session<'a, C>
        = TestVisit<'a, C>
    where
        C: NumberedConsumer + 'a;
}
impl<C: NumberedConsumer> VisitServicePort for TestVisit<'_, C> {
    fn visit(&mut self, visit: VisitRequest<'_>, symbols: &mut Symbols) -> Result<(), WalkError> {
        let deliveries = match self.0 {
            TestReader::CheckNotes(expected) => {
                assert_eq!(*expected, visit.notes);
                0_usize
            }
            TestReader::Abort => std::panic::resume_unwind(Box::new(TestReader::Abort)),
            TestReader::Fail => return Err(WalkError::Unsupported),
            TestReader::FailAfterDelivery => 1_usize,
            TestReader::Deliver(count) => *count,
        };
        let mut fact_words = workers::dictionaries(Off).layer(&FrozenDictionary::default());
        let mut named_words = workers::dictionaries(Off).layer(&FrozenDictionary::default());
        let notes = Bytes::default();
        let fields = FieldNames(Vec::new());
        let mut facts = DummyFacts;
        let tree = FileColumns::default();
        for _ in 0_usize..deliveries {
            C::Session::from((&mut *self.1, &mut facts)).consume(
                NumberedFile {
                    tree: &tree,
                    words: &[],
                    fact_words: &mut fact_words,
                    named_words: &mut named_words,
                    fields: &fields,
                    completeness: FileCompleteness {
                        syntax: SyntaxCompleteness::Complete,
                        lexical: SyntaxCompleteness::Complete,
                    },
                    notes: &notes,
                },
                symbols,
            );
        }
        if matches!(self.0, TestReader::FailAfterDelivery) {
            return Err(WalkError::Library);
        }
        Ok(())
    }
}

#[test]
fn selected_reader_controls_delivery_and_the_unclaimed_path_skips_it() {
    check(&make_test_lend_svc());
}
fn check<S>(service: &S)
where
    S: FileLendServicePort<TestStore, Off>,
{
    with_visit(&make_test_visit_svc(), |file, scratch, policies| {
        let demand = FileDemand::default();
        let mut findings = FileAnswers::default();
        let mut sink = NoopSink;
        assert_eq!(
            visit_test_reader(
                policies,
                service,
                file,
                scratch,
                &mut findings,
                &mut sink,
                &mut TestReader::Fail
            )
            .status,
            Err(ScanError::Walk(WalkError::Unsupported))
        );
        assert_eq!(findings.rules.len(), 0);
        assert_eq!(
            S::Session::from((service, &mut *scratch, &mut sink, policies.0, policies.1))
                .evaluate_no_lend(&file, &demand, &mut findings)
                .status,
            Ok(())
        );
        assert_eq!(findings.rules.len(), 1);
        assert_eq!(
            visit_test_reader(
                policies,
                service,
                file,
                scratch,
                &mut findings,
                &mut sink,
                &mut TestReader::Deliver(1)
            )
            .status,
            Ok(())
        );
        assert_eq!(findings.rules.len(), 2);
    });
}
