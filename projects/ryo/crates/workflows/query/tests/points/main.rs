//! Integration proof that `ryo_query` enters and strictly balances every declared measuring point
//! across `QueryUseCase`, `RowsUseCase`, `BudgetService`, `SpreadService`, and outbound adapters.

#![expect(
    clippy::expect_used,
    reason = "integration points test fails fast when setup or scripted doubles encounter unexpected calls"
)]
use core::marker::PhantomData;
use fake_store::{Store as PointsStore, TestTable as PointsAnswers};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use query_fixture::QueryScenario;
use ryo_engine::completeness::types::CompletenessInputs;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::{
    AbsentWord, AnswerWords, BudgetCheck, ClosedPopulations, CompletenessParts, CrossFileAnswer,
    CrossFileAnswers, CrossFileEnv, CrossFileError, CrossFileParts, CrossFileRun,
    CrossFileServicePort, CrossFileSink, CrossFileSource, CrossFileSpread, FileAnswers, FileRead,
    Handover, Handovers, JobRules, MissingContribution, OpenCounters, PopulationParts,
    ProjectInputs, ProjectPopulation, ProjectSource, ProjectSourceParts, RuleAnswer, RuleOutcome,
    ScanCounters, ScanFile, ScanInputs, ScanResult, ScanServicePort, ScanWorkers, SerialSpread,
    TransferVocabulary, WorkerState,
};
use ryo_language::{
    FilePath, FileProject, FileTrees, GivenProjectInventory, LanguageConnection, LanguageError,
    LanguagePort, LinkedNames, ManifestReading, ObservedEntries, ObservedEntryState, ProjectAnswer,
    ProjectEntries, ProjectFileRows, ProjectSearchScope, ProjectToRead, RootPath, SourcePath,
    SymbolTableService, Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    CompareService, FunctionItems, KernelsService, OperatorCall, OperatorCatalogService,
    OperatorItems, Prepare as _, PrepareService, RelationInput, RuleOrdinal, RunService,
    StepNumber, StepScope, StopsService,
};
use ryo_plan::KindCheckService;
use ryo_plan::lower::interface::{
    LowerServicePort as _, MergeServicePort, MergeSessionsServicePort,
};
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, EmitSubject, LowerParts, Plan, PlanEmit, PlanRelation,
    PlannedRule, RelationSource, RuleEmit, RuleId, WorkerRule, WrittenText,
};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    LoadRequest, LoadedRules, Programs, RefusedRule, RuleCoverage, RuleRefusal,
};
use ryo_query::application::pipeline::errors::PipelineError;
use ryo_query::application::pipeline::types::CheckedBatchResult;
use ryo_query::inbound::use_cases::query::interface::{QueryFactoryServicePort as _, QueryUseCase};
use ryo_query::inbound::use_cases::query::types::{PipelineEnv, PipelineParts};
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::inbound::use_cases::rows::types::{RowsEnv, RowsPorts};
use ryo_query::outbound::cache::factory as cache_factory;
use ryo_query::outbound::cache::types::{BuildIdentity, CacheBuild, CacheDirectory, CacheLocation};
use ryo_query::outbound::corpus::factory as corpus_factory;
use ryo_query::outbound::corpus::types::{
    CorpusListing, OriginatingRoot, ProjectAuthorityInputs, RepositorySource, SkippedDirectories,
};
use ryo_query::outbound::load::factory as load_factory;
use ryo_query::outbound::memory::factory as memory_factory;
use ryo_query::outbound::memory::types::{BudgetBasisPoints, MemoryBudget, MemoryBytes};
use ryo_query::outbound::path_globs::factory as path_globs_factory;
use ryo_query::outbound::query_headings::factory as query_headings_factory;
use ryo_query::outbound::refusal::factory as refusal_factory;
use ryo_query::outbound::scheduler::factory as scheduler_factory;
use ryo_query::outbound::scheduler::types::WorkersAsked;
use ryo_query::outbound::session_report::factory as session_report_factory;
use ryo_query::outbound::session_report::factory::CheckSessionLineConnection;
use ryo_query::{
    CacheOutboundPort, ClosedInventory, Corpus, CorpusOutboundPort, EmittedRow, Glob, GlobSchema,
    LoadOutboundPort, MemoryError, MemoryOutboundPort, NamedQuery, PathGlobsOutboundPort,
    PipelineServicePort, QueryApplicability, QueryError, QueryHeadingsOutboundPort, QueryReport,
    QueryRequest, RefusalOutboundPort, RequestHosts, RowLimit, RowsError, RunRequest,
    SchedulerOutboundPort, SessionReportOutboundPort, SourceLanguage,
};
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::{KindVocabularies, RelationName};
use ryo_relations::{
    CatalogService, DescriptionService, FormService, RowEncoder, RowWriterService,
};
use ryo_ryoql::{QueryView, RuleText, RyoQlQuery};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, ShapeColumn};
use ryo_table::tables::types::WorkerShare;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::ThreadId;
use std::{fs, thread};
use tempfile::TempDir;

/// Witness wrapper implementing [`QueryUseCase`] for `entry-traits-witnessed`.
struct Measured<U>(U);

impl<U: QueryUseCase> QueryUseCase for Measured<U> {
    fn query(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, QueryError>> {
        self.0.query(requests)
    }
}

/// A caller-owned pipeline that reports an unavailable file for every requested root.
struct OfflinePipeline<'a>(&'a str);

impl PipelineServicePort for OfflinePipeline<'_> {
    fn execute(&self, requests: Vec<QueryRequest>) -> Vec<Result<QueryReport, PipelineError>> {
        requests
            .into_iter()
            .map(|request| {
                Ok(QueryReport {
                    unread: vec![ryo_query::Unread {
                        path: FilePath::from(self.0.to_owned()),
                        reason: ryo_query::ReadFailure::from(format!(
                            "{} offline",
                            request.root.display()
                        )),
                    }],
                    ..QueryReport::default()
                })
            })
            .collect()
    }

    fn execute_checked<G, E>(
        &self,
        requests: Vec<QueryRequest>,
        before_publish: G,
    ) -> CheckedBatchResult<E>
    where
        G: FnOnce() -> Result<(), E> + Send,
        E: Send,
    {
        CheckedBatchResult {
            results: self.execute(requests),
            publish_gate: before_publish(),
        }
    }
}

#[test]
fn both_workflows_use_the_callers_pipeline_and_recorder() {
    let kit = TestInstruments::default();
    let root = Path::new("mirror");
    let query = make_query(
        r#"let rows = select lines from "filesystem.line-count"; emit rows subject lines key(lines);"#,
    );
    let rules = BTreeMap::from([(
        RuleId::try_from(WrittenText::from("local".to_owned())).expect("id"),
        named(query.clone()),
    )]);
    let expected = vec![ryo_query::Unread {
        path: FilePath::from("missing.rs".to_owned()),
        reason: ryo_query::ReadFailure::from("mirror offline".to_owned()),
    }];
    let file = String::from("missing.rs");
    let findings = ryo_query::factory::new((OfflinePipeline(&file), kit.clone())).query();
    assert_eq!(
        findings.query(vec![disk_request(root, rules)]),
        vec![Ok(QueryReport {
            unread: expected.clone(),
            ..QueryReport::default()
        })],
    );

    let table = ryo_query::factory::new((
        OfflinePipeline(&file),
        memory_factory::sysinfo(MemoryBudget::Unbounded, kit.clone()),
        query_headings_factory::empty(kit.clone()),
        kit.clone(),
    ))
    .rows();
    let report = table
        .rows(RunRequest {
            root: root.to_path_buf(),
            queries: vec![query],
            limit: RowLimit::from(2_usize),
        })
        .expect("rows with one unread file");
    assert_eq!(report.unread, expected);

    let events = kit.snapshot();
    let calls = |name: &'static str| {
        let entered = RecordedEvent::Entered(PointName::from(name));
        events.iter().filter(|event| **event == entered).count()
    };
    assert_eq!(calls("query.call"), 1);
    assert_eq!(calls("query.rows"), 1);
    // Budget lookup, pre-run check and the gate passed to execute_checked.
    assert_eq!(calls("query.rows.memory"), 3);
}

/// Recorded instrumentation event.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RecordedEvent {
    /// A measuring point was entered.
    Entered(PointName),
    /// A measuring point was left.
    Left(PointName),
    /// An outcome was recorded.
    Answered(PointName, OutcomeName),
}

/// Shared internal recording state with per-thread LIFO nesting validation.
#[derive(Default)]
struct RecordingState {
    /// Ordered events recorded across all threads.
    events: Vec<RecordedEvent>,
    /// Per-thread active span stack enforcing strict LIFO nesting.
    stacks: Vec<(ThreadId, Vec<PointName>)>,
}

/// Shared recording measurement kit verifying per-thread LIFO nesting for every point.
#[derive(Clone, Default)]
struct TestInstruments(Arc<Mutex<RecordingState>>);

impl TestInstruments {
    /// Returns a snapshot of all recorded events and asserts every thread's stack is empty.
    fn snapshot(&self) -> Vec<RecordedEvent> {
        let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for (tid, stack) in &guard.stacks {
            assert!(
                stack.is_empty(),
                "unclosed spans remain on thread {tid:?}: {stack:?}"
            );
        }
        guard.events.clone()
    }
}

impl Instruments for TestInstruments {
    type Start = (ThreadId, PointName);

    fn enter(&self, point: PointName) -> Self::Start {
        let tid = thread::current().id();
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, stack)) = guard.stacks.iter_mut().find(|(id, _)| *id == tid) {
            stack.push(point);
        } else {
            guard.stacks.push((tid, vec![point]));
        }
        guard.events.push(RecordedEvent::Entered(point));
        (tid, point)
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        let (expected_tid, point) = start;
        let current_tid = thread::current().id();
        assert_eq!(
            current_tid, expected_tid,
            "span {point:?} entered on {expected_tid:?} but left on {current_tid:?}"
        );
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let top = guard
            .stacks
            .iter_mut()
            .find(|(id, _)| *id == current_tid)
            .and_then(|(_, stack)| stack.pop());
        assert_eq!(
            top,
            Some(point),
            "LIFO nesting violated on {current_tid:?}: expected {point:?}, popped {top:?}"
        );
        guard.events.push(RecordedEvent::Left(point));
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .events
            .push(RecordedEvent::Answered(point, outcome));
    }
}

/// Zero-cost measurement kit for inner kernel collaborators.
#[derive(Clone, Copy, Default)]
struct InnerOff;

impl Instruments for InnerOff {
    type Start = ();
    fn enter(&self, _point: PointName) -> Self::Start {}
    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

#[path = "../support/query/fixtures.rs"]
mod query_fixture;

#[test]
fn unknown_query_mode_cannot_measure_a_different_graph() {
    for mode in ["", "cross_file_glob"] {
        let result = QueryScenario::<(), ()>::prepare(
            mode,
            |_| panic!("unexpected single query"),
            |_| panic!("unexpected query pair"),
        );
        let Err(error) = result else {
            panic!("unexpected query scenario");
        };
        assert_eq!(
            error.to_string(),
            format!("unknown query replay mode {mode:?}")
        );
    }
}

#[test]
fn query_modes_bind_the_expected_recording_graphs() {
    let prepare = |mode| {
        QueryScenario::prepare(mode, std::convert::identity, |label| [label; 2])
            .expect("known query mode")
    };
    assert!(matches!(
        prepare("warm_cache"),
        QueryScenario::WarmCache(["replay-warm", "replay-warm"])
    ));
    assert!(matches!(
        prepare("edit_invalidation"),
        QueryScenario::EditInvalidation(["replay-edit", "replay-edit"])
    ));
    assert!(matches!(
        prepare("refusal"),
        QueryScenario::Refusal("replay-refusal")
    ));
    assert!(matches!(
        prepare("cross_file_globs"),
        QueryScenario::CrossFileGlobs("replay-cross")
    ));
}

#[path = "../support/tables/fake.rs"]
mod fake_store;

/// Worker scratch handle for `PointsScan`.
struct PointsScratch;

impl WorkerState for PointsScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Fake `Scan` emitting one row per file and rule while observing the file via `file.observe`.
#[derive(Clone, Copy, Default)]
struct PointsScan<D>(PhantomData<fn() -> D>);

/// Relation projector shared by scan and cross-file workers.
type FixtureProjector<I> = FormService<RowEncoder<I>, RowWriterService<I>, I>;

impl<D: InternServicePort<Instruments = TestInstruments>> ScanWorkers for PointsScan<D> {
    type Instruments = TestInstruments;
    type Store = PointsStore;
    type Host = RequestHosts;
    type Project = ProjectPopulation<
        PointsStore,
        TestInstruments,
        SymbolTableService,
        FixtureProjector<TestInstruments>,
        D,
    >;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = PointsScratch
    where
        Self: 's;
    fn share<'p>(&self, _inputs: ScanInputs<'p, Self::Host>) -> Self::Shared<'p>
    where
        Self::Host: 'p,
    {
    }
    fn open<'s, 'p>(
        &'s self,
        _shared: &'s Self::Shared<'p>,
        _share: WorkerShare,
        _rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        Self::Host: 'p,
    {
        PointsScratch
    }
}

impl<D: InternServicePort<Instruments = TestInstruments>> ScanServicePort for PointsScan<D> {
    fn scan<'s, X, O>(
        &'s self,
        file: ScanFile<'_, Self::Project, O>,
        _scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        _cross_file: &mut X,
    ) -> ScanResult
    where
        X: CrossFileSink<Self::Store, Self::Instruments>,
        O: FileProject,
    {
        let _observed = file.observe.entry(Path::new(<&str>::from(file.path)));
        let len = match file.read {
            FileRead::Available { bytes, .. } => {
                let raw: &[u8] = bytes.into();
                u64::try_from(raw.len()).unwrap_or(u64::MAX)
            }
            FileRead::Missing(_) | FileRead::Unreadable(_) => 0_u64,
        };
        for enabled in file.rules.rules {
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::Rows {
                    rows: PointsAnswers {
                        kinds: vec![CellKind::Number],
                        rows: vec![(vec![CellWord::from(len)], 1_u32, 1_u32)],
                        index: Vec::new(),
                    },
                    words: AnswerWords::new(),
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

/// Minimal `MissingContribution` helper.
#[derive(Clone, Copy, Default)]
struct PointsMissing;

impl MissingContribution for PointsMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

/// Empty `LanguagePort`.
#[derive(Clone, Copy, Default)]
struct PointsLanguage;

impl LanguagePort for PointsLanguage {
    type Instruments = TestInstruments;
    fn connections(&self) -> &[LanguageConnection] {
        &[]
    }
    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }
    fn linked(&self) -> LinkedNames {
        LinkedNames::default()
    }
    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }
    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }
    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons::default()
    }
}

/// Fake `CrossFileServicePort` returning one cross-file answer per closed rule.
struct PointsCrossFile<Backend>(Backend);

/// Worker types for the real population and handover services.
struct CfEnv<Prefix, B, Trees, D>(PhantomData<(Prefix, B, Trees, D)>);
impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: InternServicePort<Instruments = TestInstruments>,
> CrossFileEnv for CfEnv<Prefix, B, Trees, D>
{
    type Dictionaries = D;
    type Trees = Trees;
    type Language = PointsLanguage;
    type Stores = PointsStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<TestInstruments>;
    type Symbols = SymbolTableService;
    type Projector = FixtureProjector<TestInstruments>;
    type Run = RunService<
        KernelsService<CompareService<TestInstruments>, TestInstruments, D>,
        StopsService<TestInstruments, Prefix>,
        TestInstruments,
    >;
    type Locate = Trees::Locate;
    type Spread = SerialSpread<TestInstruments>;
    type Budget = B;
    type Missing = PointsMissing;
    type Instruments = TestInstruments;
}
/// Bind the population and handover worker to the selected tree lookup.
fn points_cross_file<B, Trees, D>(
    budget: B,
    rec: TestInstruments,
    dictionaries: D,
    trees: Trees,
) -> PointsCrossFile<
    impl CrossFileServicePort<
        Instruments = TestInstruments,
        Stores = PointsStore,
        Store = PointsStore,
        Dictionaries = D,
        Host = RequestHosts,
        Symbols = SymbolTableService,
        Projector = FixtureProjector<TestInstruments>,
    >,
>
where
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: InternServicePort<Instruments = TestInstruments>,
{
    PointsCrossFile(
        ryo_engine::factory::new({
            let sources = ProjectSourceParts {
                language: Arc::new(PointsLanguage),
                stores: Arc::new(PointsStore),
                catalog: Arc::new(CatalogService),
                symbols: Arc::new(SymbolTableService),
                dictionaries,
                instruments: rec,
            };
            CrossFileParts::<CfEnv<_, _, _, _>, _, _> {
                completeness: CompletenessParts {
                    runner: RunService::new(
                        KernelsService::new(
                            &OperatorCatalogService::new(
                                OperatorItems::all(),
                                sources.instruments.clone(),
                            ),
                            CompareService::new(FunctionItems::all(), sources.instruments.clone()),
                            sources.dictionaries.clone(),
                            sources.instruments.clone(),
                        ),
                        StopsService::new(
                            FunctionItems::all(),
                            ryo_operators::factory::new(
                                sources.instruments.clone(),
                                trees.lookup().clone(),
                            )
                            .prefix(),
                            sources.instruments.clone(),
                        ),
                        sources.instruments.clone(),
                    ),
                    operators: OperatorCatalogService::new(
                        OperatorItems::all(),
                        sources.instruments.clone(),
                    ),
                    classifier: ryo_engine::factory::new(CompletenessInputs {
                        instruments: sources.instruments.clone(),
                    })
                    .completeness(),
                },
                locate: trees.locate(),
                spread: SerialSpread::new(sources.instruments.clone()),
                budget,
                missing: PointsMissing,
                trees,
                population: ryo_engine::factory::new(PopulationParts {
                    description: DescriptionService,
                    projector: FormService::new(
                        RowEncoder::new(sources.instruments.clone()),
                        RowWriterService::new(sources.instruments.clone()),
                        sources.instruments.clone(),
                    ),
                    sources,
                })
                .population(),
            }
        })
        .cross_file(),
    )
}

impl<D, Backend> CrossFileServicePort for PointsCrossFile<Backend>
where
    D: InternServicePort<Instruments = TestInstruments>,
    Backend: CrossFileServicePort<
            Instruments = TestInstruments,
            Stores = PointsStore,
            Store = PointsStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<TestInstruments>,
        >,
{
    type Stores = PointsStore;
    type Dictionaries = D;
    type Store = PointsStore;
    type Host = RequestHosts;
    type Instruments = TestInstruments;
    type Symbols = SymbolTableService;
    type Projector = FixtureProjector<Self::Instruments>;

    fn project_population<O>(
        &self,
        _programs: &Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<
        PointsStore,
        TestInstruments,
        SymbolTableService,
        Self::Projector,
        Self::Dictionaries,
    >
    where
        O: FileProject,
    {
        let service = &self.0;
        let empty = ryo_programs::programs(
            FrozenDictionary::default(),
            TextId::from(0_u32),
            Vec::new(),
            Vec::new(),
        );
        service.project_population(&empty, &[], inputs)
    }

    fn handover(
        &self,
        prefix: &FrozenDictionary,
        absent: AbsentWord,
        vocabularies: &[TransferVocabulary<'_>],
    ) -> Handover<Self::Store> {
        self.0.handover(prefix, absent, vocabularies)
    }

    fn file<'a>(
        &'a self,
        handover: &'a mut Handover<Self::Store>,
    ) -> impl CrossFileSink<Self::Store, Self::Instruments> + 'a {
        self.0.file(handover)
    }

    fn receive(&self, _handover: &mut Handover<Self::Store>) {}

    fn cross_file<O>(
        &self,
        run: CrossFileRun<'_, Self::Host, O>,
        _handed: Handovers<Self::Store>,
        _retained: &mut ClosedPopulations<PointsAnswers>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject + CrossFileSource,
    {
        let mut rules = Vec::new();
        for req in run.requests {
            for closed in req.rules {
                rules.push(CrossFileAnswer {
                    request: req.request,
                    rule: closed.rule,
                    answer: RuleAnswer::Rows {
                        rows: PointsAnswers {
                            kinds: vec![CellKind::Number],
                            rows: vec![(vec![CellWord::from(7_u64)], 1_u32, 1_u32)],
                            index: Vec::new(),
                        },
                        words: AnswerWords::new(),
                        partial: Vec::new(),
                    },
                    skipped: Box::new([]),
                    partial: Box::new([]),
                });
            }
        }
        Ok(CrossFileAnswers {
            rules,
            unread: Box::new([]),
            dependencies: Vec::new(),
        })
    }
}

/// Lowering environment for preparing test programs.
struct PointsLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<InnerOff>,
    /// Recorder for merge and normalization.
    instruments: InnerOff,
}

impl MergeSessionsServicePort for PointsLowerEnv {
    fn merge(&self) -> impl MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// `ryo_programs::load::interface::LoadServicePort` double supporting file-local, cross-file (`"cross_file"`), and broken (`"???"`) rules.
#[derive(Clone, Copy, Default)]
struct PointsProgramsLoad;

/// Builds a synthetic [`Plan`] from parsed rules for `PointsProgramsLoad`.
fn build_points_plan(planned_rules: Vec<PlannedRule>) -> Plan {
    Plan {
        indices: planned_rules
            .iter()
            .enumerate()
            .map(|(ix, planned)| (planned.rule, Count::from(ix)))
            .collect(),
        relations: vec![PlanRelation {
            name: RelationName::from("filesystem.line-count".to_owned()),
            source: RelationSource::Catalog(Relation::FilesystemLineCount),
            shape: Shape::from(vec![ShapeColumn {
                name: ColumnName::from("lines".to_owned()),
                kind: CellKind::Number,
            }]),
        }],
        rules: planned_rules,
        unplanned: Vec::new(),
    }
}

/// Lowers and prepares every planned rule in `plan` into [`LoadEntry`] items.
fn admit_planned_rules(
    plan: &Plan,
    is_cross_file_by_ord: &BTreeMap<RuleOrdinal, bool>,
    dictionary: &mut Dictionary,
    entries: &mut Vec<LoadEntry>,
) {
    let lower = ryo_plan::factory::new(LowerParts {
        sessions: PointsLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(OperatorItems::all(), InnerOff),
            instruments: InnerOff,
        },
        expand: {
            let arguments = ryo_plan::factory::new(InnerOff).arguments();
            let parsers = ryo_plan::factory::new((arguments.clone(), InnerOff)).parsers();
            let text =
                ryo_plan::factory::new((arguments.clone(), parsers.clone(), InnerOff)).text_ops();
            let calls = ryo_plan::factory::new((arguments.clone(), parsers, text, InnerOff))
                .operator_calls();
            ryo_plan::factory::new((
                CatalogService,
                OperatorCatalogService::new(OperatorItems::all(), InnerOff),
                arguments,
                calls,
                InnerOff,
            ))
            .expansion()
        },
        kind_check: KindCheckService::new(
            CatalogService,
            CompareService::new(FunctionItems::all(), InnerOff),
            InnerOff,
        ),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(InnerOff),
            ryo_plan::factory::new(InnerOff).sessions(),
        ))
        .typing(),
        passes: ryo_plan::factory::new(InnerOff).passes(),
        partition: ryo_plan::factory::new(InnerOff).partition(),
        instruments: InnerOff,
    })
    .lower();
    let prepare = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(OperatorItems::all(), InnerOff),
            CompareService::new(FunctionItems::all(), InnerOff),
            ryo_symbols::factory::new(InnerOff),
            InnerOff,
        ),
        ryo_symbols::factory::new(InnerOff),
        InnerOff,
    );
    for planned in &plan.rules {
        let worker = [WorkerRule {
            rule: planned.rule,
            given: Vec::new(),
            binding: BindingNumber(Count::from(0_usize)),
            slice: BindingSlice::Ordinary,
        }];
        let prepared = lower.logical(plan, &worker, |logical, _| {
            prepare
                .prepare(logical, &[], dictionary)
                .expect("points fixture logical program prepares")
        });
        let emit_scope = if is_cross_file_by_ord
            .get(&planned.rule)
            .copied()
            .unwrap_or(false)
        {
            StepScope::CrossFile
        } else {
            StepScope::PerFile
        };
        entries.push(LoadEntry {
            rule: planned.rule,
            result: Ok(AdmittedRule {
                plan: prepared,
                bases: Box::new([]),
                hosted: Box::new([]),
                admission: Admission {
                    file_cells: HostFiles::Unkeyed,
                    sliced_host: HostSlicing::Unsliced,
                    file_inventory: InventoryNeed::Unneeded,
                    layout: LayoutUse::Unproved,
                },
                coverage: vec![(
                    BindingSlice::Ordinary,
                    RuleCoverage {
                        emit: emit_scope,
                        frontiers: Box::new([]),
                        reads: Box::new([]),
                        negative_file: Box::new([]),
                        negative_project: Box::new([]),
                    },
                )],
            }),
        });
    }
}

impl LoadServicePort for PointsProgramsLoad {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let dictionary_service = ryo_symbols::factory::new(InnerOff);
        let mut dictionary = dictionary_service.layer(&FrozenDictionary::default());
        let _empty = dictionary_service.intern(&mut dictionary, TextBytes::from(&[][..]));
        let absent = dictionary_service.reserve(&mut dictionary, TextBytes::from(&[][..]));
        let mut planned_rules = Vec::new();
        let mut entries = Vec::new();
        let mut refused = Vec::new();
        let mut is_cross_file_by_ord = BTreeMap::new();

        for pack in request.packs {
            for rule in pack.rules {
                let debug_text = match rule.text {
                    RuleText::Written(text) => format!("{text:?}"),
                    RuleText::Missing => String::from("???"),
                };
                if debug_text.contains("???") {
                    let refusal = RuleRefusal::UnknownRelation {
                        name: RelationName::from("broken".to_owned()),
                    };
                    refused.push(RefusedRule {
                        rule: rule.ordinal,
                        refusal: refusal.clone(),
                    });
                    entries.push(LoadEntry {
                        rule: rule.ordinal,
                        result: Err(refusal),
                    });
                    continue;
                }
                let cross = debug_text.contains("cross_file");
                let _prev = is_cross_file_by_ord.insert(rule.ordinal, cross);
                let (scope, cut) = if cross {
                    (StepScope::CrossFile, RuleCut::ProjectOnly)
                } else {
                    (StepScope::PerFile, RuleCut::FileLocal)
                };
                planned_rules.push(PlannedRule {
                    rule: rule.ordinal,
                    steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
                    emit: RuleEmit::Written(PlanEmit {
                        step: StepNumber::from(0_usize),
                        subject: EmitSubject::from("lines".to_owned()),
                        key: vec![ColumnName::from("lines".to_owned())],
                        subject_column: ColumnNumber::from(0_u32),
                    }),
                    cut,
                    slice: RuleSlice::Unsliced,
                    scopes: vec![scope],
                });
            }
        }

        let plan = build_points_plan(planned_rules);
        admit_planned_rules(&plan, &is_cross_file_by_ord, &mut dictionary, &mut entries);
        let frozen = dictionary_service.freeze(dictionary);
        LoadedRules {
            programs: ryo_programs::programs(frozen, absent, vec![plan], entries),
            refused,
        }
    }
}

/// Scripted `MemoryOutboundPort` driving budget exhaustion cleanly.
#[derive(Clone, Copy)]
struct ExceededMemory;

impl MemoryOutboundPort for ExceededMemory {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(MemoryBytes::from(100_u64))
    }
    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(MemoryBytes::from(500_u64))
    }
}

/// Generic `PipelineEnv` wiring real outbound factory adapters.
struct RealQueryEnv<Coordinator, D, Ca, Co, L, P, R, Sc, Sr> {
    dictionaries: PhantomData<(Coordinator, D)>,
    /// Phantom marker.
    _marker: PhantomData<(Ca, Co, L, P, R, Sc, Sr)>,
}

impl<
    Coordinator: CrossFileServicePort<
            Instruments = TestInstruments,
            Stores = PointsStore,
            Store = PointsStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<TestInstruments>,
        >,
    D: InternServicePort<Instruments = TestInstruments>,
    Ca,
    Co,
    L,
    P,
    R,
    Sc,
    Sr,
> PipelineEnv for RealQueryEnv<Coordinator, D, Ca, Co, L, P, R, Sc, Sr>
where
    Ca: CacheOutboundPort,
    Co: CorpusOutboundPort,
    L: LoadOutboundPort,
    P: PathGlobsOutboundPort,
    R: RefusalOutboundPort,
    Sc: SchedulerOutboundPort,
    Sr: SessionReportOutboundPort,
{
    type CrossFile = Coordinator;
    type Scan = PointsScan<D>;
    type Language = PointsLanguage;
    type Load = L;
    type Corpus = Co;
    type PathGlobs = P;
    type Cache = Ca;
    type SessionReport = Sr;
    type Refusal = R;
    type Scheduler = Sc;
    type Instruments = TestInstruments;
}

/// Grouped phantom marker for [`RealRowsEnv`].
type RowsEnvMarker<Ca, Co, L, P, R, Sc, Sr, M, H> =
    PhantomData<(fn() -> (Ca, Co, L, P), fn() -> (R, Sc, Sr, M, H))>;

/// Generic `RowsEnv` wiring real outbound factory adapters.
struct RealRowsEnv<Coordinator, D, Ca, Co, L, P, R, Sc, Sr, M, H> {
    dictionaries: PhantomData<(Coordinator, D)>,
    /// Phantom marker.
    _marker: RowsEnvMarker<Ca, Co, L, P, R, Sc, Sr, M, H>,
}

impl<
    Coordinator: CrossFileServicePort<
            Instruments = TestInstruments,
            Stores = PointsStore,
            Store = PointsStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<TestInstruments>,
        >,
    D: InternServicePort<Instruments = TestInstruments>,
    Ca,
    Co,
    L,
    P,
    R,
    Sc,
    Sr,
    M,
    H,
> RowsEnv for RealRowsEnv<Coordinator, D, Ca, Co, L, P, R, Sc, Sr, M, H>
where
    Ca: CacheOutboundPort,
    Co: CorpusOutboundPort,
    L: LoadOutboundPort,
    P: PathGlobsOutboundPort,
    R: RefusalOutboundPort,
    Sc: SchedulerOutboundPort,
    Sr: SessionReportOutboundPort,
    M: MemoryOutboundPort,
    H: QueryHeadingsOutboundPort,
{
    type CrossFile = Coordinator;
    type Scan = PointsScan<D>;
    type Language = PointsLanguage;
    type Load = L;
    type Corpus = Co;
    type PathGlobs = P;
    type Cache = Ca;
    type SessionReport = Sr;
    type Refusal = R;
    type Scheduler = Sc;
    type Memory = M;
    type Headings = H;
    type Instruments = TestInstruments;
}

/// Builds a valid file-local or cross-file query.
fn make_query(body: &str) -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(body)).expect("query parses")
}

/// Builds a disk [`QueryRequest`] pointing at `repo_root` with the supplied rules.
fn disk_request(repo_root: &Path, rules: BTreeMap<RuleId, NamedQuery>) -> QueryRequest {
    QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: repo_root.to_path_buf(),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    }
}

/// Builds a `NamedQuery` wrapper.
fn named(query: RyoQlQuery) -> NamedQuery {
    NamedQuery {
        observations: Vec::new(),
        query,
        applicability: QueryApplicability::Always,
        parameters: BTreeMap::new(),
        include: Vec::new(),
        exclude: Vec::new(),
    }
}

/// Builds a `QueryUseCase` over real outbound factories sharing `kit`, `repo_root`, and `cache_dir`.
fn build_query_use_case(
    repo_root: &Path,
    cache_dir: &Path,
    kit: &TestInstruments,
) -> Measured<impl QueryUseCase> {
    let conn = CheckSessionLineConnection::default();
    let sched = scheduler_factory::rayon(WorkersAsked::from(2_u32), kit.clone());
    let cache = cache_factory::file(
        CacheLocation {
            directory: CacheDirectory::from(cache_dir.to_path_buf()),
            build: CacheBuild::Explicit(BuildIdentity::from("points-test-build")),
        },
        kit.clone(),
    );
    let corpus = corpus_factory::ignore(
        RootPath::from(repo_root.to_string_lossy().into_owned()),
        Vec::new(),
        SkippedDirectories::default(),
        kit.clone(),
    );
    let uc = ryo_query::factory::new(PipelineParts::<RealQueryEnv<_, _, _, _, _, _, _, _, _>> {
        scan: PointsScan(PhantomData),
        cross_file: points_cross_file(
            ryo_engine::factory::new(kit.clone()).budget(),
            kit.clone(),
            ryo_symbols::factory::new(kit.clone()),
            ryo_language::testing::trees::factory::new(kit.clone()),
        ),
        language: PointsLanguage,
        load: load_factory::programs(PointsProgramsLoad, kit.clone()),
        corpus,
        path_globs: path_globs_factory::globset(kit.clone()),
        cache,
        session_report: session_report_factory::check_session_line(conn, kit.clone()),
        refusal: refusal_factory::unspanned(kit.clone()),
        scheduler: sched,
        instruments: kit.clone(),
    })
    .bind_findings();
    Measured(uc)
}

/// Minimal `FileProject` double for direct the scheduler-backed spread invocation.
struct EmptyProject(ProjectSearchScope);

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(Vec::new())
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

impl CrossFileSource for EmptyProject {
    fn read_bytes(&self, _path: SourcePath<'_>) -> ProjectSource {
        ProjectSource::Unavailable
    }
}

/// `CrossFileEnv` wiring the scheduler-backed spread directly.
struct SpreadEnv<Prefix, B, Trees, S, D>(PhantomData<(Prefix, B, Trees, S, D)>);

impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: InternServicePort<Instruments = TestInstruments>,
    S: CrossFileSpread<PointsStore> + 'static,
> CrossFileEnv for SpreadEnv<Prefix, B, Trees, S, D>
{
    type Dictionaries = D;
    type Trees = Trees;
    type Language = PointsLanguage;
    type Stores = PointsStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<TestInstruments>;
    type Symbols = SymbolTableService;
    type Projector = FixtureProjector<TestInstruments>;
    type Run = RunService<
        KernelsService<CompareService<TestInstruments>, TestInstruments, D>,
        StopsService<TestInstruments, Prefix>,
        TestInstruments,
    >;
    type Locate = Trees::Locate;
    type Spread = S;
    type Budget = B;
    type Missing = PointsMissing;
    type Instruments = TestInstruments;
}

/// Exercises the scheduler-backed spread through `CrossFileServicePort::cross_file` to trigger `query.spread.cross_file`.
fn exercise_spread_point(kit: &TestInstruments) {
    let sched = scheduler_factory::rayon(WorkersAsked::from(2_u32), kit.clone());
    let trees = ryo_language::testing::trees::factory::new(kit.clone());
    let service = ryo_engine::factory::new({
        let sources = ProjectSourceParts {
            language: Arc::new(PointsLanguage),
            stores: Arc::new(PointsStore),
            catalog: Arc::new(CatalogService),
            symbols: Arc::new(SymbolTableService),
            dictionaries: ryo_symbols::factory::new(kit.clone()),
            instruments: kit.clone(),
        };
        CrossFileParts::<SpreadEnv<_, _, _, _, _>, _, _> {
            completeness: CompletenessParts {
                runner: RunService::new(
                    KernelsService::new(
                        &OperatorCatalogService::new(OperatorItems::all(), kit.clone()),
                        CompareService::new(FunctionItems::all(), kit.clone()),
                        ryo_symbols::factory::new(kit.clone()),
                        kit.clone(),
                    ),
                    StopsService::new(
                        FunctionItems::all(),
                        ryo_operators::factory::new(kit.clone(), trees.lookup().clone()).prefix(),
                        kit.clone(),
                    ),
                    kit.clone(),
                ),
                operators: OperatorCatalogService::new(OperatorItems::all(), kit.clone()),
                classifier: ryo_engine::factory::new(CompletenessInputs {
                    instruments: kit.clone(),
                })
                .completeness(),
            },
            locate: trees.locate(),
            spread: ryo_query::factory::new((sched, kit.clone())).spread(),
            budget: ryo_engine::factory::new(kit.clone()).budget(),
            missing: PointsMissing,
            trees,
            population: ryo_engine::factory::new(PopulationParts {
                description: DescriptionService,
                projector: FormService::new(
                    RowEncoder::new(kit.clone()),
                    RowWriterService::new(kit.clone()),
                    kit.clone(),
                ),
                sources,
            })
            .population(),
        }
    })
    .cross_file();
    let mut retained = ClosedPopulations::new();
    let run = CrossFileRun::<RequestHosts, EmptyProject> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let ans = service
        .cross_file(run, Handovers(Vec::new()), &mut retained)
        .expect("cross-file spread run succeeds");
    assert!(ans.rules.is_empty(), "empty run produces zero rule answers");
}

/// Exercises `RowsUseCase` on both within-budget and over-budget paths.
fn exercise_rows_points(
    repo_dir: &Path,
    cache_dir: &Path,
    local_q: RyoQlQuery,
    kit: &TestInstruments,
) {
    let conn = CheckSessionLineConnection::default();
    let rows_root = RootPath::from(repo_dir.to_string_lossy().into_owned());
    let rows_uc = ryo_query::factory::new((
        RowsPorts::<RealRowsEnv<_, _, _, _, _, _, _, _, _, _, _>> {
            scan: PointsScan(PhantomData),
            cross_file: points_cross_file(
                ryo_engine::factory::new(kit.clone()).budget(),
                kit.clone(),
                ryo_symbols::factory::new(kit.clone()),
                ryo_language::testing::trees::factory::new(kit.clone()),
            ),
            language: PointsLanguage,
            load: load_factory::programs(PointsProgramsLoad, kit.clone()),
            corpus: corpus_factory::ignore(
                rows_root.clone(),
                Vec::new(),
                SkippedDirectories::default(),
                kit.clone(),
            ),
            path_globs: path_globs_factory::globset(kit.clone()),
            cache: cache_factory::file(
                CacheLocation {
                    directory: CacheDirectory::from(cache_dir.to_path_buf()),
                    build: CacheBuild::Explicit(BuildIdentity::from("points-rows-build")),
                },
                kit.clone(),
            ),
            session_report: session_report_factory::check_session_line(conn.clone(), kit.clone()),
            refusal: refusal_factory::unspanned(kit.clone()),
            scheduler: scheduler_factory::rayon(WorkersAsked::from(2_u32), kit.clone()),
            memory: memory_factory::sysinfo(
                MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(9999_u16)),
                kit.clone(),
            ),
            headings: query_headings_factory::empty(kit.clone()),
        },
        kit.clone(),
    ))
    .bind_rows();
    let rows_ok = rows_uc.rows(RunRequest {
        root: repo_dir.to_path_buf(),
        queries: vec![local_q.clone()],
        limit: RowLimit::from(2_usize),
    });
    assert!(rows_ok.is_ok(), "rows within budget succeeds");

    let rows_over = ryo_query::factory::new((
        RowsPorts::<RealRowsEnv<_, _, _, _, _, _, _, _, _, _, _>> {
            scan: PointsScan(PhantomData),
            cross_file: points_cross_file(
                ryo_engine::factory::new(kit.clone()).budget(),
                kit.clone(),
                ryo_symbols::factory::new(kit.clone()),
                ryo_language::testing::trees::factory::new(kit.clone()),
            ),
            language: PointsLanguage,
            load: load_factory::programs(PointsProgramsLoad, kit.clone()),
            corpus: corpus_factory::ignore(
                rows_root,
                Vec::new(),
                SkippedDirectories::default(),
                kit.clone(),
            ),
            path_globs: path_globs_factory::globset(kit.clone()),
            cache: cache_factory::file(
                CacheLocation {
                    directory: CacheDirectory::from(cache_dir.to_path_buf()),
                    build: CacheBuild::Explicit(BuildIdentity::from("points-rows-over")),
                },
                kit.clone(),
            ),
            session_report: session_report_factory::check_session_line(conn, kit.clone()),
            refusal: refusal_factory::unspanned(kit.clone()),
            scheduler: scheduler_factory::rayon(WorkersAsked::from(1_u32), kit.clone()),
            memory: ExceededMemory,
            headings: query_headings_factory::empty(kit.clone()),
        },
        kit.clone(),
    ))
    .bind_rows();
    let over_err = rows_over.rows(RunRequest {
        root: repo_dir.to_path_buf(),
        queries: vec![local_q],
        limit: RowLimit::from(5_usize),
    });
    assert!(
        matches!(over_err, Err(RowsError::MemoryBudgetExceeded { .. })),
        "rows over budget returns MemoryBudgetExceeded"
    );
}

/// Collects every `const *POINT*` byte-string literal declared under `src/**/constants.rs`
/// so the points suite never drifts from the crate's declared measuring constants.
fn discover_declared_point_literals() -> BTreeSet<String> {
    fn walk(dir: &Path, out: &mut BTreeSet<String>) {
        let entries = fs::read_dir(dir).expect("read src directory");
        for entry in entries {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.file_name().and_then(|name| name.to_str()) == Some("constants.rs") {
                let text = fs::read_to_string(&path).expect("read constants.rs");
                for stmt in text.split(';') {
                    let compact = stmt.replace('\n', " ");
                    let Some((_, after_const)) = compact.split_once("const ") else {
                        continue;
                    };
                    let Some((ident, rhs)) = after_const.split_once(':') else {
                        continue;
                    };
                    let name = ident.trim();
                    if (name.starts_with("POINT_") || name.ends_with("_POINT"))
                        && let Some((_, after_b)) = rhs.split_once("b\"")
                        && let Some((literal, _)) = after_b.split_once('"')
                    {
                        let _inserted = out.insert(literal.to_owned());
                    }
                }
            } else {
                // Non-constants source file; skip.
            }
        }
    }
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = BTreeSet::new();
    walk(&src_dir, &mut found);
    assert!(
        !found.is_empty(),
        "must discover declared POINT constants under src/"
    );
    found
}

/// Selecting one execution graph binds exactly one syntax prefix.
const WORKER_PREFIX: &str = "ryo_operators::worker::service::prefix";

/// Verify construction counts independently of the query and cross-file spans.
fn assert_prefix_selections(kit: &TestInstruments, expected: usize) {
    let events = kit.snapshot();
    let selections = events.iter().filter(|event| {
        matches!(event, RecordedEvent::Entered(point) if <&str>::from(*point) == WORKER_PREFIX)
    });
    assert_eq!(
        selections.count(),
        expected,
        "one prefix per constructed worker"
    );
}

/// Verifies every declared measuring point was entered and strictly balanced (LIFO per thread).
fn assert_all_points_entered_and_balanced(kit: &TestInstruments) {
    let mut expected_points = discover_declared_point_literals();
    // The query fixtures bind worker graphs and run the engine's population and spread services.
    // These nested phases must reach the query recorder and balance on the same thread.
    expected_points.extend(
        [
            "cross_file.carry.join",
            "cross_file.cross_file",
            "cross_file.last_reader.count",
            "cross_file.project_population",
            "cross_file.share",
            WORKER_PREFIX,
        ]
        .map(String::from),
    );
    let events = kit.snapshot();
    let mut enters: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut leaves: BTreeMap<&'static str, usize> = BTreeMap::new();
    for event in &events {
        match *event {
            RecordedEvent::Entered(point) => {
                *enters.entry(<&'static str>::from(point)).or_insert(0_usize) += 1_usize;
            }
            RecordedEvent::Left(point) => {
                *leaves.entry(<&'static str>::from(point)).or_insert(0_usize) += 1_usize;
            }
            RecordedEvent::Answered(_, _) => {}
        }
    }

    for name in &expected_points {
        let entered = enters.get(name.as_str()).copied().unwrap_or(0_usize);
        let left = leaves.get(name.as_str()).copied().unwrap_or(0_usize);
        assert!(
            entered > 0_usize,
            "declared measuring point {name:?} was never entered"
        );
        assert_eq!(
            entered, left,
            "measuring point {name:?} had unbalanced enter ({entered}) vs leave ({left})"
        );
    }
    for (point, entered) in &enters {
        let left = leaves.get(point).copied().unwrap_or(0_usize);
        assert_eq!(
            *entered, left,
            "recorded measuring point {point:?} had unbalanced enter ({entered}) vs leave ({left})"
        );
        assert!(
            expected_points.contains(*point),
            "entered undeclared measuring point {point:?}"
        );
    }
}

/// Verifies warm cache replay outcomes (`cache.read=loaded`, `query.query.kept=found`, zero `query.query.job`).
fn assert_warm_cache_hit_outcomes(
    repo_dir: &Path,
    cache_dir: &Path,
    rules: BTreeMap<RuleId, NamedQuery>,
    cold_rows: &[EmittedRow],
) {
    let warm_kit = TestInstruments::default();
    let uc2 = build_query_use_case(repo_dir, cache_dir, &warm_kit);
    let warm_report = uc2
        .query(vec![disk_request(repo_dir, rules)])
        .remove(0_usize)
        .expect("warm query succeeds");
    assert_eq!(
        warm_report.rows, cold_rows,
        "warm query must return exact same rows as cold query"
    );
    assert_prefix_selections(&warm_kit, 1);
    let warm_events = warm_kit.snapshot();
    let calls = |name: &str| {
        warm_events
            .iter()
            .filter(|ev| {
                matches!(ev, RecordedEvent::Entered(point) if <&'static str>::from(*point) == name)
            })
            .count()
    };
    assert_eq!(
        calls("query.merge_overlays"),
        1,
        "warm hits still resolve the file inventory"
    );
    for point in ["query.project_digest", "query.scope_key"] {
        assert_eq!(
            calls(point),
            1,
            "warm cache lookup must derive {point} once"
        );
    }
    for point in [
        "query.partition_compatible_groups",
        "query.build_routed_shards_with_keeping",
        "query.decode_slot_answers",
    ] {
        assert_eq!(calls(point), 0, "warm cache hit must bypass {point}");
    }
    assert!(
        warm_events.iter().any(|ev| matches!(
            ev,
            RecordedEvent::Answered(point, outcome)
                if <&'static str>::from(*point) == "cache.read"
                    && <&'static str>::from(*outcome) == "loaded"
        )),
        "warm hit must record cache.read=loaded"
    );
    assert!(
        warm_events.iter().any(|ev| matches!(
            ev,
            RecordedEvent::Answered(point, outcome)
                if <&'static str>::from(*point) == "query.query.kept"
                    && <&'static str>::from(*outcome) == "found"
        )),
        "warm hit must record query.query.kept=found"
    );
    assert!(
        !warm_events.iter().any(|ev| matches!(
            ev,
            RecordedEvent::Entered(point) if <&'static str>::from(*point) == "query.query.job"
        )),
        "warm hit must enter zero query.query.job spans"
    );
}

/// Exercises remaining outbound adapter measuring points (budget, spread, rayon, globset, corpus).
fn exercise_outbound_points(repo_dir: &Path, kit: &TestInstruments) {
    let budget_svc = ryo_query::factory::new((
        memory_factory::sysinfo(
            MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(9999_u16)),
            kit.clone(),
        ),
        MemoryBytes::from(u64::MAX),
        kit.clone(),
    ))
    .budget();
    let budget_check = budget_svc
        .check(RuleOrdinal::from(0_u32))
        .expect("budget check within u64::MAX succeeds");
    assert_eq!(
        budget_check,
        BudgetCheck::Fits,
        "resident memory must fit inside u64::MAX budget"
    );

    exercise_spread_point(kit);

    let multi_sched = scheduler_factory::rayon(WorkersAsked::from(2_u32), kit.clone());
    let spread_out = multi_sched
        .spread(vec![1_usize, 2_usize], |_job, item| item * 10_usize)
        .expect("rayon spread succeeds");
    assert_eq!(
        spread_out.values,
        vec![10_usize, 20_usize],
        "rayon spread must return ordered mapped values"
    );

    let globs_port = path_globs_factory::globset(kit.clone());
    let sample_glob = Glob::try_from(GlobSchema::from("*.txt".to_owned())).expect("valid glob");
    globs_port.parse(&sample_glob).expect("glob parses");

    let rows_root = RootPath::from(repo_dir.to_string_lossy().into_owned());
    let corpus_port = corpus_factory::ignore(
        rows_root.clone(),
        Vec::new(),
        SkippedDirectories::default(),
        kit.clone(),
    );
    let sample_path = FilePath::from("a.txt".to_owned());
    let stat = corpus_port.stat(&sample_path).expect("stat succeeds");
    assert!(
        matches!(stat, ryo_query::outbound::corpus::types::FileStat::Found(_)),
        "a.txt must be found by stat"
    );
    let exec = corpus_port
        .executable(&sample_path)
        .expect("executable succeeds");
    assert_eq!(
        exec,
        ryo_query::outbound::corpus::types::FileExecutable::PosixNotExecutable,
        "regular text file must report PosixNotExecutable"
    );
    let missing = corpus_port.missing_contribution(
        &OriginatingRoot::from(rows_root),
        &FilePath::from("missing.txt".to_owned()),
    );
    assert!(
        !missing.as_ref().is_empty(),
        "missing_contribution returns non-empty diagnostic"
    );
    let mut observed_count = 0_usize;
    corpus_port.observed(|_path, _state| observed_count += 1_usize);
    assert_eq!(
        observed_count, 0_usize,
        "fresh ignore corpus with no observe_entry calls must report zero observations"
    );
}

#[test]
fn every_declared_measuring_point_is_entered_and_strictly_balanced() {
    let kit = TestInstruments::default();
    let repo_dir = TempDir::new().expect("repo tempdir");
    let cache_dir = TempDir::new().expect("cache tempdir");

    fs::write(repo_dir.path().join("a.txt"), "hello world\n").expect("write a.txt");
    fs::write(repo_dir.path().join("b.txt"), "second file\n").expect("write b.txt");
    fs::write(repo_dir.path().join("c.txt"), "third file\n").expect("write c.txt");

    let local_q = make_query(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    );
    let cross_q = make_query(
        "let cross_file = select lines from \"filesystem.line-count\";\nemit cross_file subject lines key(lines);",
    );
    let broken_q = make_query("let broken = ???;");

    let mut rules = BTreeMap::new();
    let _p1 = rules.insert(
        RuleId::try_from(WrittenText::from("r_local".to_owned())).expect("id"),
        named(local_q.clone()),
    );
    let _p2 = rules.insert(
        RuleId::try_from(WrittenText::from("r_cross".to_owned())).expect("id"),
        named(cross_q),
    );

    let uc1 = build_query_use_case(repo_dir.path(), cache_dir.path(), &kit);
    let cold_report = uc1
        .query(vec![disk_request(repo_dir.path(), rules.clone())])
        .remove(0_usize)
        .expect("cold query succeeds");
    assert!(!cold_report.rows.is_empty(), "cold query emits rows");

    assert_warm_cache_hit_outcomes(
        repo_dir.path(),
        cache_dir.path(),
        rules.clone(),
        &cold_report.rows,
    );

    fs::write(repo_dir.path().join("b.txt"), "edited file content!\n").expect("edit b.txt");
    let uc3 = build_query_use_case(repo_dir.path(), cache_dir.path(), &kit);
    let edited_report = uc3
        .query(vec![disk_request(repo_dir.path(), rules)])
        .remove(0_usize)
        .expect("edited query succeeds");
    assert_ne!(
        edited_report.rows, cold_report.rows,
        "edited file must recompute updated rows"
    );

    let mut broken_rules = BTreeMap::new();
    let _p3 = broken_rules.insert(
        RuleId::try_from(WrittenText::from("r_bad".to_owned())).expect("id"),
        named(broken_q),
    );
    assert!(
        matches!(
            uc3.query(vec![disk_request(repo_dir.path(), broken_rules)])
                .first(),
            Some(Err(QueryError::Unrunnable { .. }))
        ),
        "broken rule refuses via RefusalOutboundPort"
    );

    // The refused request reuses the edited query graph. The warm hit owns its own recorder.
    assert_prefix_selections(&kit, 2);
    exercise_rows_points(repo_dir.path(), cache_dir.path(), local_q, &kit);
    // Within-budget and over-budget row readers each bind a cross-file worker.
    assert_prefix_selections(&kit, 4);
    exercise_outbound_points(repo_dir.path(), &kit);
    // The direct scheduler-backed spread binds the final worker.
    assert_prefix_selections(&kit, 5);
    assert_all_points_entered_and_balanced(&kit);
}
