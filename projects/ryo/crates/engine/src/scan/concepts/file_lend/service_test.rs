//! Unit tests for `FileLendService::visit_with_reader` and `effective_notes`.
use super::interface::FileLendServicePort;
use super::service::effective_notes;
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::crossing_origins::types::{
    FileTablesRequest, ProjectFileRead, WitnessAvailability,
};
use crate::scan::concepts::evaluation::interface::EvaluationServicePort;
use crate::scan::concepts::evaluation::types::WorkerFile;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::interface::FileVisitServicePort;
use crate::scan::concepts::file_visit::types::{FileDemand, FilePreparation, ScanScratch};
use crate::scan::concepts::outcomes::types::{
    BindingPlace, FileAnswers, RuleAnswer, RuleCount, RuleOutcome, ScanCounters, ScanResult,
};
use crate::scan::concepts::rule_eval;
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::errors::{FileRefusal, ProjectRefusal, ScanError};
use crate::scan::interface::CrossFileSink;
use crate::scan::service_test::RecordingSink;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, ExecutablePermission, FileBytes, FileLanguage,
    FileRead, JobRules, ProjectNotes, RequestPlace, ScanBinding, ScanFile, ScanInputs, ScanLoad,
    ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::{ScreenFile, ScreenServicePort as Screen};
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use crate::selection::interface::SelectionServicePort as _;
use crate::selection::types::ScreeningPassInputs;
use crate::{CompletenessParts, HostValue};
use instrumentation::{Instruments, Off};
use ryo_language::{
    ByteSlice, Bytes, FactAnswer, FactSource, FieldNames, FileCompleteness, FilePath, FileProject,
    FileRows, FillCompleteness, FillExtent, LanguageNaming, NamedRequest, NoteRequest,
    NumberedConsumer, NumberedFile, ObservedEntries, ObservedEntryState, ProjectSearchScope,
    RootPath, SourcePath, SymbolTable, SymbolTableService, SymbolText, Symbols, SyntaxCompleteness,
    TypedReader, VisitRequest, WalkError,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    Demand, FileBuffers, HostedNumber, OperatorCatalogService, OperatorFault, OperatorItems,
    PlanInputs, PlanNodeId, PreparedProgram, RenderOutcome, RenderRequest, Resources, RuleOrdinal,
    Run,
};
use ryo_plan::lower::types::{BindingNumber, BindingSlice, StepNodes};
use ryo_plan::partition::types::RuleCut;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::{
    BindEntry, BindRequest, BoundEmit, BoundPrograms, BoundRule, Programs, RuleReads,
};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::{CatalogService, TermsService};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, Count, NameText};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::BTreeMap;
use std::iter::Empty;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

type TestStore = Store;

struct EmptyHost;
impl HostTables for EmptyHost {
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
impl<K: Instruments> ProjectTables<K> for StubProject {
    fn reads_in_visit(&self) -> NoteRequest {
        self.wants_notes
    }
    fn witness<W>(
        &self,
        _part: Relation,
        _path: SourcePath<'_>,
        _file: FileId,
        _words: &mut Dictionary,
        _sink: &mut W,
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
        ryo_programs::bound_programs(
            PreparedProgram::default(),
            StepNodes::from(BTreeMap::new()),
            Vec::new(),
            entries,
        )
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
    fn contents<F>(
        &self,
        _screens: &Screens,
        _bindings: &[BindingNumber],
        _file: &F,
        _scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        verdicts.fill(Verdict::Skip);
    }
    fn checks<F>(
        &self,
        _screens: &Screens,
        _bindings: &[BindingNumber],
        _file: &F,
        _scratch: &mut ScreenScratch,
        _verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
    }
}

struct StubRunner<Prefix>(Prefix);
impl<Prefix: PrefixServicePort> Run<TestStore> for StubRunner<Prefix> {
    type Prefix = Prefix;
    fn prefix(&self) -> &Self::Prefix {
        &self.0
    }
    fn run(
        &self,
        _program: &PreparedProgram,
        _node: PlanNodeId,
        _buffers: &mut FileBuffers<TestStore>,
        _inputs: &mut impl PlanInputs<TestStore>,
        _resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
    fn as_of_excluding(
        &self,
        _program: &PreparedProgram,
        _node: PlanNodeId,
        _excluded_files: &[CellWord],
        _buffers: &mut FileBuffers<TestStore>,
        _inputs: &mut impl PlanInputs<TestStore>,
        _resources: &mut impl Resources,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
}

fn empty_programs() -> Programs {
    let dict_service = ryo_symbols::factory::new(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    ryo_programs::programs(dict_service.freeze(dict), absent, Vec::new(), Vec::new())
}

fn make_scan_file<'a>(
    enabled: &'a [EnabledRule],
    observe: &'a StubObserve,
    projects: &'a [StubProject],
    root: &'a RootPath,
) -> ScanFile<'a, StubProject, StubObserve> {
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
        observe,
        project_tables: projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root,
    }
}

fn make_test_lend_svc() -> impl FileLendServicePort<TestStore, Off> {
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let pass = crate::factory::new(ScreeningPassInputs {
        screen: StubScreen,
        symbols: SymbolTableService,
        dictionaries: ryo_symbols::factory::new(Off),
        table: crate::scan::service_test::fake_store::table(Off),
        lookup: trees.lookup().clone(),
        instruments: Off,
    })
    .screening_pass();
    let prefix = ryo_operators::factory::new(Off, trees.lookup().clone()).prefix();
    super::factory::new(
        crate::scan::concepts::evaluation::factory::new(
            pass,
            rule_eval::factory::new(
                CompletenessParts {
                    runner: StubRunner(prefix.clone()),
                    operators: OperatorCatalogService::new(OperatorItems::all(), Off),
                    classifier: crate::completeness::factory::new(Off),
                },
                ryo_symbols::factory::new(Off),
                crate::scan::service_test::fake_store::table(Off),
                trees.lookup().clone(),
                Off,
            ),
            prefix,
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            trees.lookup().clone(),
            Off,
        ),
        SymbolTableService,
        Off,
    )
}

fn make_test_visit_svc<L>(locate: L) -> impl FileVisitServicePort<Store, Locate = L>
where
    L: LocateServicePort,
{
    crate::scan::concepts::file_visit::factory::new(
        FilePreparation {
            stores: Store::default(),
            bind: StubBind,
            prepare_screens: StubScreen,
        },
        locate,
        CatalogService,
        TermsService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        Off,
    )
}

fn with_visit<L>(
    locate: L,
    run: impl FnOnce(
        ScanFile<'_, StubProject, StubObserve>,
        &mut ScanScratch<'_, TestStore, L, EmptyHost, (), Off>,
        &[ScanBinding],
    ),
) where
    L: LocateServicePort,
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
    let visit = make_test_visit_svc(locate);
    let shared = visit.share(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &paths,
        hosted: &hosts,
    });
    let core = visit.open_core(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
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
    let file = make_scan_file(&enabled, &observe, &projects, &root);
    run(file, &mut scratch, &bindings);
}

#[test]
fn unavailable_worker_refuses_visit_without_touching_loaned_symbols() {
    with_visit(
        crate::scan::service_test::fake_store::trees(Off).locate(),
        |file, scratch, _bindings| {
            let lend_svc = make_test_lend_svc();
            let mut findings = FileAnswers::default();
            let mut sink = RecordingSink::default();
            // Refusing a visit without the core must not discard the retained symbol table.
            let core = scratch.core_mut().expect("worker core");
            let empty = ByteSlice::from(&b""[..]);
            let marker = NameText::from("retained");
            let symbol = SymbolTable::intern_derived(
                &SymbolTableService,
                &mut core.visit_symbols,
                empty,
                marker,
            );
            let loan = Option::take(&mut scratch.core);
            let missing = visit_test_reader(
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
            let retained = scratch.core_mut().expect("worker core");
            assert_eq!(
                SymbolTable::text_of(&SymbolTableService, &retained.visit_symbols, empty, symbol),
                SymbolText::Text(marker),
            );
        },
    );
}

#[test]
fn reader_unwind_clears_and_reuses_the_worker_symbol_arena() {
    with_visit(
        crate::scan::service_test::fake_store::trees(Off).locate(),
        |file, scratch, _bindings| {
            let service = make_test_lend_svc();
            let mut findings = FileAnswers::default();
            let mut sink = RecordingSink::default();
            let empty = ByteSlice::from(&b""[..]);
            let table = SymbolTableService;
            let address = |symbols: &Symbols, symbol| match table.text_of(symbols, empty, symbol) {
                SymbolText::Text(text) => Some(<&str>::from(text).as_ptr()),
                SymbolText::NoBytes | SymbolText::NotUtf8 => None,
            };

            // A short spelling on retry must fit the worker's existing derived-byte allocation.
            let symbols = &mut scratch.core_mut().expect("worker core").visit_symbols;
            let spelling = "retained".repeat(64);
            let first = table.intern_derived(symbols, empty, NameText::from(spelling.as_str()));
            let retained = address(symbols, first).expect("stored spelling");
            let aborted = std::panic::catch_unwind(AssertUnwindSafe(|| {
                visit_test_reader(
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
                .core_mut()
                .expect("returned worker core")
                .visit_symbols;
            assert_eq!(table.text_of(returned, empty, first), SymbolText::NoBytes);
            let next = table.intern_derived(returned, empty, NameText::from("next"));
            assert_eq!(address(returned, next), Some(retained));
        },
    );
}

#[test]
fn visit_with_reader_reports_not_delivered_walk_error_and_effective_notes() {
    with_visit(
        crate::scan::service_test::fake_store::trees(Off).locate(),
        |file, scratch, bindings| {
            assert_eq!(
                effective_notes::<_, _, Off>(&file, bindings),
                NoteRequest::Wanted
            );
            let lend_svc = make_test_lend_svc();
            let mut findings = FileAnswers::default();
            let mut sink = RecordingSink::default();
            let mut read = |mut reader: TestReader, output: &mut FileAnswers<TestStore>| {
                visit_test_reader(&lend_svc, file, scratch, output, &mut sink, &mut reader).status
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
            let aborted = std::panic::catch_unwind(AssertUnwindSafe(|| {
                read(TestReader::Abort, &mut findings)
            }));
            let payload = aborted.expect_err("reader unwinds during the visit");
            assert!(matches!(
                payload.downcast_ref::<TestReader>(),
                Some(TestReader::Abort)
            ));
            read(TestReader::Deliver(1), &mut findings)
                .expect("the same worker can deliver the next file after an aborted visit");
            assert_eq!(findings.rules.len(), 1);
        },
    );
}

#[test]
fn walk_error_after_delivery_preserves_prior_findings_and_allows_worker_reuse() {
    with_visit(
        crate::scan::service_test::fake_store::trees(Off).locate(),
        |file, scratch, _bindings| {
            let service = make_test_lend_svc();
            let mut sink = RecordingSink::default();
            let prior = BindingPlace(Count::from(1_usize));
            let mut findings = FileAnswers::default();
            findings.rules.push(RuleOutcome {
                binding: prior,
                answer: RuleAnswer::Empty {
                    partial: Vec::new(),
                },
            });
            let mut read = |mut reader: TestReader, output: &mut FileAnswers<TestStore>| {
                visit_test_reader(&service, file, scratch, output, &mut sink, &mut reader).status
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
        },
    );
}

fn visit_test_reader<R, L>(
    lend_svc: &impl FileLendServicePort<TestStore, Off>,
    file: ScanFile<'_, StubProject, StubObserve>,
    scratch: &mut ScanScratch<'_, TestStore, L, EmptyHost, (), Off>,
    findings: &mut FileAnswers<TestStore>,
    sink: &mut RecordingSink,
    reader: &mut R,
) -> ScanResult
where
    R: TypedReader,
    L: LocateServicePort,
{
    let demand = FileDemand::default();
    lend_svc.visit_with_reader(
        WorkerFile {
            file,
            demand: &demand,
            scratch,
            findings,
            sink,
        },
        reader,
    )
}

struct DummyFacts;
impl FactSource for DummyFacts {
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fill(
        &mut self,
        _relation: Relation,
        _demand: &Demand,
        _words: &mut Dictionary,
        _out: &mut dyn TableFill,
    ) -> FactAnswer {
        FactAnswer::Answered(FillExtent::Whole)
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        &mut self,
        _request: NamedRequest<'_, '_>,
        _out: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        Vec::new()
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

pub(in crate::scan) enum TestReader {
    Abort,
    Fail,
    FailAfterDelivery,
    Deliver(usize),
}
impl TypedReader for TestReader {
    fn visit(
        &mut self,
        _request: VisitRequest<'_>,
        symbols: &mut Symbols,
        consume: &mut impl NumberedConsumer,
    ) -> Result<(), WalkError> {
        let deliveries = match self {
            Self::Abort => std::panic::resume_unwind(Box::new(Self::Abort)),
            Self::Fail => return Err(WalkError::Unsupported),
            Self::FailAfterDelivery => 1_usize,
            Self::Deliver(count) => *count,
        };
        let mut fact_words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
        let mut named_words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
        let notes = Bytes::default();
        let fields = FieldNames(Vec::new());
        let mut facts = DummyFacts;
        let tree = FileColumns::default();
        for _ in 0_usize..deliveries {
            consume.consume(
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
                    facts: &mut facts,
                },
                symbols,
            );
        }
        if matches!(self, Self::FailAfterDelivery) {
            return Err(WalkError::Library);
        }
        Ok(())
    }
}

#[test]
fn selected_reader_controls_delivery_and_the_unclaimed_path_skips_it() {
    let trees = crate::scan::service_test::fake_store::trees(Off);
    let pass = crate::factory::new(ScreeningPassInputs {
        screen: StubScreen,
        symbols: SymbolTableService,
        dictionaries: ryo_symbols::factory::new(Off),
        table: crate::scan::service_test::fake_store::table(Off),
        lookup: trees.lookup().clone(),
        instruments: Off,
    })
    .screening_pass();
    let prefix = ryo_operators::factory::new(Off, trees.lookup().clone()).prefix();
    let service = super::factory::new(
        crate::scan::concepts::evaluation::factory::new(
            pass,
            rule_eval::factory::new(
                CompletenessParts {
                    runner: StubRunner(prefix.clone()),
                    operators: OperatorCatalogService::new(OperatorItems::all(), Off),
                    classifier: crate::completeness::factory::new(Off),
                },
                ryo_symbols::factory::new(Off),
                crate::scan::service_test::fake_store::table(Off),
                trees.lookup().clone(),
                Off,
            ),
            prefix,
            ryo_symbols::factory::new(Off),
            crate::scan::service_test::fake_store::table(Off),
            trees.lookup().clone(),
            Off,
        ),
        SymbolTableService,
        Off,
    );
    check(&service);
    with_visit(trees.locate(), |file, scratch, _bindings| {
        check_selected_rule(&service, file, scratch);
    });
}

fn check(service: &impl FileLendServicePort<TestStore, Off>) {
    let visit = make_test_visit_svc(crate::scan::service_test::fake_store::trees(Off).locate());
    let shared = visit.share(ScanInputs::<EmptyHost> {
        loads: &[],
        bindings: &[],
        languages: &[],
        targets: &[],
        paths: &[],
        hosted: &[],
    });
    let core = visit.open_core(&shared, WorkerShare(Count::from(1_usize)), JobRules(&[]));
    let open_counters = core.open_counters;
    let mut scratch = ScanScratch::from_parts(Some(core), open_counters, Vec::new(), Off);
    let observe = StubObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let file = make_scan_file(&[], &observe, &[], &root);
    let demand = FileDemand::default();
    let mut findings = FileAnswers::default();
    let mut sink = RecordingSink::default();
    assert_eq!(
        service.evaluate_no_lend(WorkerFile {
            file,
            demand: &demand,
            scratch: &mut scratch,
            findings: &mut findings,
            sink: &mut sink
        }),
        ScanResult {
            counters: ScanCounters::default(),
            status: Ok(())
        }
    );
    assert_eq!(
        service.visit_with_reader(
            WorkerFile {
                file,
                demand: &demand,
                scratch: &mut scratch,
                findings: &mut findings,
                sink: &mut sink
            },
            &mut TestReader::Deliver(1)
        ),
        ScanResult {
            counters: ScanCounters {
                files_lent: Count::from(1_usize),
                ..ScanCounters::default()
            },
            status: Ok(())
        }
    );
    assert_eq!(
        service.visit_with_reader(
            WorkerFile {
                file,
                demand: &demand,
                scratch: &mut scratch,
                findings: &mut findings,
                sink: &mut sink
            },
            &mut TestReader::Deliver(0)
        ),
        ScanResult {
            counters: ScanCounters::default(),
            status: Err(ScanError::NotDelivered)
        }
    );
    assert!(findings.rules.is_empty());
}

fn check_selected_rule(
    service: &impl FileLendServicePort<TestStore, Off>,
    file: ScanFile<'_, StubProject, StubObserve>,
    scratch: &mut ScanScratch<'_, TestStore, impl LocateServicePort, EmptyHost, (), Off>,
) {
    let demand = FileDemand::default();
    let mut findings = FileAnswers::default();
    let mut sink = RecordingSink::default();
    assert_eq!(
        service.visit_with_reader(
            WorkerFile {
                file,
                demand: &demand,
                scratch,
                findings: &mut findings,
                sink: &mut sink
            },
            &mut TestReader::Fail
        ),
        ScanResult {
            counters: ScanCounters::default(),
            status: Err(ScanError::Walk(WalkError::Unsupported))
        }
    );
    assert_eq!(findings.rules.len(), 0);
    assert_eq!(
        service.evaluate_no_lend(WorkerFile {
            file,
            demand: &demand,
            scratch,
            findings: &mut findings,
            sink: &mut sink
        }),
        ScanResult {
            counters: ScanCounters {
                skipped: RuleCount::from(1_u64),
                ..ScanCounters::default()
            },
            status: Ok(())
        }
    );
    assert_eq!(findings.rules.len(), 1);
    assert_eq!(
        service.visit_with_reader(
            WorkerFile {
                file,
                demand: &demand,
                scratch,
                findings: &mut findings,
                sink: &mut sink
            },
            &mut TestReader::Deliver(1)
        ),
        ScanResult {
            counters: ScanCounters {
                files_lent: Count::from(1_usize),
                skipped: RuleCount::from(1_u64),
                ..ScanCounters::default()
            },
            status: Ok(())
        }
    );
    assert_eq!(findings.rules.len(), 2);
}

struct RejectEvaluation(Arc<AtomicUsize>);

impl EvaluationServicePort<TestStore, Off> for RejectEvaluation {
    fn evaluate_file_body<L, H, P, O, F>(
        &self,
        worker: WorkerFile<'_, '_, TestStore, L, H, P, O, Off, impl CrossFileSink<TestStore, Off>>,
        lent: Option<LentFile<'_, F>>,
    ) -> ScanResult
    where
        L: LocateServicePort,
        P: ProjectTables<Off>,
        O: FileProject,
        F: FactAccess,
    {
        assert_eq!(worker.file.file, FileId::from(0_u32));
        let _previous_calls = self.0.fetch_add(1, Ordering::SeqCst);
        ScanResult {
            counters: ScanCounters {
                files_lent: Count::from(usize::from(lent.is_some())),
                ..ScanCounters::default()
            },
            status: Err(ScanError::ProjectTables(FileRefusal::Project(
                ProjectRefusal::from("denied".to_owned()),
            ))),
        }
    }
}

#[test]
fn selected_evaluator_handles_the_first_delivery_once_and_never_runs_on_reader_failure() {
    let calls = Arc::new(AtomicUsize::new(0));
    let service = super::factory::new(
        RejectEvaluation(Arc::clone(&calls)),
        SymbolTableService,
        Off,
    );
    with_visit(
        crate::scan::service_test::fake_store::trees(Off).locate(),
        |file, scratch, _bindings| {
            let demand = FileDemand::default();
            let mut findings = FileAnswers::default();
            let mut sink = RecordingSink::default();
            let refusal = Err(ScanError::ProjectTables(FileRefusal::Project(
                ProjectRefusal::from("denied".to_owned()),
            )));
            let host = service.evaluate_no_lend(WorkerFile {
                file,
                demand: &demand,
                scratch,
                findings: &mut findings,
                sink: &mut sink,
            });
            assert_eq!(host.status, refusal);
            assert_eq!(host.counters.files_lent, Count::from(0_usize));
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            let empty = ByteSlice::from(&b""[..]);
            let before_failure = SymbolTableService.intern_derived(
                &mut scratch.core_mut().expect("worker core").visit_symbols,
                empty,
                NameText::from("aborted file"),
            );
            let failed = visit_test_reader(
                &service,
                file,
                scratch,
                &mut findings,
                &mut sink,
                &mut TestReader::Fail,
            );
            assert_eq!(failed.status, Err(ScanError::Walk(WalkError::Unsupported)));
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            let returned = &scratch.core_mut().expect("worker core").visit_symbols;
            assert_eq!(
                SymbolTableService.text_of(returned, empty, before_failure),
                SymbolText::NoBytes
            );
            let delivered = visit_test_reader(
                &service,
                file,
                scratch,
                &mut findings,
                &mut sink,
                &mut TestReader::Deliver(1),
            );
            assert_eq!(delivered.status, refusal);
            assert_eq!(delivered.counters.files_lent, Count::from(1_usize));
            assert_eq!(calls.load(Ordering::SeqCst), 2);
            let duplicate = visit_test_reader(
                &service,
                file,
                scratch,
                &mut findings,
                &mut sink,
                &mut TestReader::Deliver(2),
            );
            assert_eq!(duplicate.status, Err(ScanError::NotDelivered));
            assert_eq!(duplicate.counters.files_lent, Count::from(1_usize));
            assert_eq!(calls.load(Ordering::SeqCst), 3);
            assert!(findings.rules.is_empty());
        },
    );
}
