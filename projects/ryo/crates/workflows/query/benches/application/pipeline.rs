//! Replay the `pipeline` application service across all four corpora.
use crate::fake_store::{Store as ReplayStore, TestTable as ReplayAnswers};
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::{CorpusFixture, InnerOff, format_report};
use instrumentation::Instruments;
use ryo_engine::completeness::types::CompletenessInputs;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::{
    AbsentWord, AnswerWords, ClosedPopulations, CompletenessParts, CrossFileAnswer,
    CrossFileAnswers, CrossFileEnv, CrossFileError, CrossFileParts, CrossFileRun,
    CrossFileServicePort, CrossFileSink, CrossFileSource, FileAnswers, FileRead, Handover,
    Handovers, JobRules, MissingContribution, OpenCounters, PopulationParts, ProjectInputs,
    ProjectPopulation, ProjectSourceParts, RowKeeping, RuleAnswer, RuleOutcome, ScanCounters,
    ScanFile, ScanInputs, ScanResult, ScanServicePort, ScanWorkers, SerialSpread,
    TransferVocabulary, WorkerState,
};
use ryo_language::{
    FilePath, FileProject, FileTrees, GivenProjectInventory, LanguagePortService, Languages,
    RootPath, SymbolTableService, ToolMessage,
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
    PlannedRule, RelationSource, RuleEmit, WorkerRule,
};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    LoadRequest, LoadedRules, Programs, RefusedRule, RuleCoverage, RuleRefusal,
};
use ryo_query::PipelineServicePort;
use ryo_query::application::pipeline::types::UnclaimedPolicy;
use ryo_query::domain::admit::types::SourceLanguage;
use ryo_query::domain::route::types::RequestHosts;
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::query::types::{PipelineEnv, PipelineParts};
use ryo_query::outbound::cache::errors::CacheError;
use ryo_query::outbound::cache::factory as cache_factory;
use ryo_query::outbound::cache::interface::CacheOutboundPort;
use ryo_query::outbound::cache::types::{CachePersistence, Kept};
use ryo_query::outbound::corpus::factory as corpus_factory;
use ryo_query::outbound::corpus::interface::CorpusOutboundPort;
use ryo_query::outbound::corpus::types::SkippedDirectories;
use ryo_query::outbound::load::factory as load_factory;
use ryo_query::outbound::load::interface::LoadOutboundPort;
use ryo_query::outbound::path_globs::factory as path_globs_factory;
use ryo_query::outbound::path_globs::interface::PathGlobsOutboundPort;
use ryo_query::outbound::refusal::factory as refusal_factory;
use ryo_query::outbound::refusal::interface::RefusalOutboundPort;
use ryo_query::outbound::scheduler::factory as scheduler_factory;
use ryo_query::outbound::scheduler::interface::SchedulerOutboundPort;
use ryo_query::outbound::session_report::factory as session_report_factory;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::service::RowEncoder;
use ryo_relations::description::types::RelationName;
use ryo_relations::form::service::FormService;
use ryo_relations::row_writer::service::RowWriterService;
use ryo_relations::{CatalogService, DescriptionService};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_ryoql::RuleText;
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, ShapeColumn};
use ryo_table::tables::types::WorkerShare;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::marker::PhantomData;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

/// Grouped phantom marker for [`ReplayPipelineEnv`].
type PipelineEnvMarker<L, C, G, K, R, F, S, I> =
    PhantomData<(fn() -> (L, C, G, K), fn() -> (R, F, S, I))>;

/// Concrete `PipelineEnv` wiring replay doubles and real adapters.
struct ReplayPipelineEnv<Coordinator, D, L, C, G, K, R, F, S, I>(
    PipelineEnvMarker<L, C, G, K, R, F, S, I>,
    PhantomData<(Coordinator, D)>,
);

impl<
    Coordinator: CrossFileServicePort<
            Instruments = I,
            Stores = ReplayStore,
            Store = ReplayStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = ReplayProjector<I>,
        >,
    D: Dictionaries<Instruments = I>,
    L,
    C,
    G,
    K,
    R,
    F,
    S,
    I,
> PipelineEnv for ReplayPipelineEnv<Coordinator, D, L, C, G, K, R, F, S, I>
where
    L: LoadOutboundPort + 'static,
    C: CorpusOutboundPort + 'static,
    G: PathGlobsOutboundPort + 'static,
    K: CacheOutboundPort + 'static,
    R: SessionReportOutboundPort + 'static,
    F: RefusalOutboundPort + 'static,
    S: SchedulerOutboundPort + 'static,
    I: Instruments,
{
    type Scan = ReplayScan<I, D>;
    type CrossFile = Coordinator;
    type Language = LanguagePortService<I>;
    type Load = L;
    type Corpus = C;
    type PathGlobs = G;
    type Cache = K;
    type SessionReport = R;
    type Refusal = F;
    type Scheduler = S;
    type Instruments = I;
}

/// Prepared state for [`PipelineReplay`].
pub(crate) struct PipelineState<S> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Materialized repository directory.
    repo_dir: TempDir,
    /// Workflow service bound to this sample's recorder and syntax lookup.
    service: S,
}

/// Replay case for `PipelineService::execute`.
pub(crate) struct PipelineReplay;

/// Construct the file-backed pipeline over the materialized corpus.
pub(crate) fn bind_pipeline<I>(root: &Path, kit: I) -> impl PipelineServicePort + use<I>
where
    I: Instruments,
{
    let root_str = root.to_string_lossy().into_owned();
    ryo_query::factory::new((
        PipelineParts::<ReplayPipelineEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: ReplayScan::default(),
            cross_file: replay_cross_file(
                ryo_engine::factory::new(kit.clone()).budget(),
                kit.clone(),
                ryo_symbols::factory::new(kit.clone()),
                ryo_language::testing::trees::factory::new(kit.clone()),
            ),
            language: LanguagePortService::new(Languages::default(), kit.clone()),
            load: load_factory::programs(ReplayProgramsLoad, kit.clone()),
            corpus: corpus_factory::ignore(
                RootPath::from(root_str),
                Vec::new(),
                SkippedDirectories::default(),
                kit.clone(),
            ),
            path_globs: path_globs_factory::globset(kit.clone()),
            cache: cache_factory::memory(kit.clone()),
            session_report: session_report_factory::off(kit.clone()),
            refusal: refusal_factory::unspanned(kit.clone()),
            scheduler: scheduler_factory::sequential(kit.clone()),
            instruments: kit,
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
    ))
    .pipeline()
}

impl<I, S, Bind> ReplayCase<RecordingKit, (I, Bind)> for PipelineReplay
where
    I: Instruments,
    S: PipelineServicePort + 'static,
    Bind: FnOnce(&Path, I) -> S,
{
    const OPERATION: OperationId = OperationId::new("query.pipeline");
    type Prepared = PipelineState<S>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, bind): (I, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = memory::load_corpus(capture)?;
        let expected = memory::expected_lines(capture, "query.pipeline\t")?;
        let repo_dir = memory::materialize_corpus(&fixture)?;
        let service = bind(repo_dir.path(), kit);
        Ok(Preparation {
            prepared: PipelineState {
                fixture,
                repo_dir,
                service,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        execute_pipeline(&state.service, &state.fixture, state.repo_dir.path())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => memory::matches_rows(checks, "query.pipeline summary", expected, &rows),
            Err(err) => checks.check("query.pipeline summary", Err(err)),
        }
    }
}

/// Worker scratch handle for [`ReplayScan`].
pub(crate) struct ReplayScratch;

impl WorkerState for ReplayScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Fake `Scan` counting newlines per file and recording scan invocations for cache-hit verification.
#[derive(Clone)]
pub(crate) struct ReplayScan<I, D> {
    /// Selects the worker type without owning a recorder.
    pub(crate) kit: PhantomData<(I, D)>,
    /// Total number of per-file `scan` calls performed.
    pub(crate) calls: Arc<AtomicUsize>,
}

impl<I, D> Default for ReplayScan<I, D> {
    fn default() -> Self {
        Self {
            kit: PhantomData,
            calls: Arc::default(),
        }
    }
}

impl<I: Instruments, D: Dictionaries<Instruments = I>> ScanWorkers for ReplayScan<I, D> {
    type Instruments = I;
    type Store = ReplayStore;
    type Host = RequestHosts;
    type Project = ProjectPopulation<ReplayStore, I, SymbolTableService, ReplayProjector<I>, D>;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = ReplayScratch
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
        ReplayScratch
    }
}

impl<I: Instruments, D: Dictionaries<Instruments = I>> ScanServicePort for ReplayScan<I, D> {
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
        let _prev = self.calls.fetch_add(1, Ordering::Relaxed);
        let _observed = file.observe.entry(Path::new(<&str>::from(file.path)));
        let lines = match file.read {
            FileRead::Available { bytes, .. } => {
                let raw: &[u8] = bytes.into();
                u64::try_from(raw.split(|byte| *byte == b'\n').count().saturating_sub(1))
                    .unwrap_or(u64::MAX)
            }
            FileRead::Missing(_) | FileRead::Unreadable(_) => 0_u64,
        };
        for enabled in file.rules.rules {
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::Rows {
                    rows: ReplayAnswers {
                        kinds: vec![CellKind::Number],
                        rows: vec![(vec![CellWord::from(lines)], 1_u32, 1_u32)],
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
pub(crate) struct ReplayMissing;

impl MissingContribution for ReplayMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

/// Internal `CrossFileEnv` used by the replay coordinator’s project population.
struct CfEnv<Prefix, B, Trees, I, D>(PhantomData<(Prefix, B, Trees, I, D)>);

/// Keep the replay and its backend on the same row representation.
pub(crate) type ReplayProjector<I> = FormService<RowEncoder<I>, RowWriterService<I>, I>;

impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    I: Instruments,
    D: Dictionaries<Instruments = I>,
> CrossFileEnv for CfEnv<Prefix, B, Trees, I, D>
{
    type Trees = Trees;
    type Dictionaries = D;
    type Language = LanguagePortService<I>;
    type Stores = ReplayStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<I>;
    type Symbols = SymbolTableService;
    type Projector = ReplayProjector<I>;
    type Run = RunService<KernelsService<CompareService<I>, I, D>, StopsService<I, Prefix>, I>;
    type Locate = Trees::Locate;
    type Spread = SerialSpread<I>;
    type Budget = B;
    type Missing = ReplayMissing;
    type Instruments = I;
}

/// Fake `CrossFileServicePort` returning one cross-file answer per closed rule.
pub(crate) struct ReplayCrossFile<Backend>(Backend);

/// Bind the population and handover worker to the selected tree lookup.
pub(crate) fn replay_cross_file<B, Trees, I, D>(
    budget: B,
    kit: I,
    dictionaries: D,
    trees: Trees,
) -> ReplayCrossFile<
    impl CrossFileServicePort<
        Instruments = I,
        Stores = ReplayStore,
        Store = ReplayStore,
        Dictionaries = D,
        Host = RequestHosts,
        Symbols = SymbolTableService,
        Projector = ReplayProjector<I>,
    >,
>
where
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    I: Instruments,
    D: Dictionaries<Instruments = I>,
{
    let items = OperatorItems::all();
    let functions = FunctionItems::all();
    let compare = CompareService::new(functions.clone(), kit.clone());
    let operators = OperatorCatalogService::new(items, kit.clone());
    let kernels = KernelsService::new(&operators, compare, dictionaries.clone(), kit.clone());
    let stops = StopsService::new(
        functions,
        ryo_operators::factory::new(kit.clone(), trees.lookup().clone()).prefix(),
        kit.clone(),
    );
    ReplayCrossFile(
        ryo_engine::factory::new({
            let sources = ProjectSourceParts {
                language: Arc::new(LanguagePortService::new(Languages::default(), kit.clone())),
                stores: Arc::new(ReplayStore),
                catalog: Arc::new(CatalogService),
                symbols: Arc::new(SymbolTableService),
                dictionaries,
                instruments: kit,
            };
            CrossFileParts::<CfEnv<_, B, Trees, I, D>, _, _> {
                completeness: CompletenessParts {
                    runner: RunService::new(kernels, stops, sources.instruments.clone()),
                    operators,
                    classifier: ryo_engine::factory::new(CompletenessInputs {
                        instruments: sources.instruments.clone(),
                    })
                    .completeness(),
                },
                locate: trees.locate(),
                spread: SerialSpread::new(sources.instruments.clone()),
                budget,
                missing: ReplayMissing,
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

impl<I: Instruments, D, Backend> CrossFileServicePort for ReplayCrossFile<Backend>
where
    D: Dictionaries<Instruments = I>,
    Backend: CrossFileServicePort<
            Instruments = I,
            Stores = ReplayStore,
            Store = ReplayStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = ReplayProjector<I>,
        >,
{
    type Stores = ReplayStore;
    type Dictionaries = D;
    type Store = ReplayStore;
    type Host = RequestHosts;
    type Instruments = I;
    type Symbols = SymbolTableService;
    type Projector = ReplayProjector<I>;

    fn project_population<O>(
        &self,
        _programs: &Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<ReplayStore, I, SymbolTableService, Self::Projector, D>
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
        _retained: &mut ClosedPopulations<ReplayAnswers>,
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
                        rows: ReplayAnswers {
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

/// Zero-cost merge session for [`ReplayProgramsLoad`].
struct ReplayLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<InnerOff>,
    /// Recorder for merge and normalization.
    instruments: InnerOff,
}

impl MergeSessionsServicePort for ReplayLowerEnv {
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
pub(crate) struct ReplayProgramsLoad;

/// Builds a synthetic [`Plan`] from parsed rules for [`ReplayProgramsLoad`].
fn build_replay_plan(planned_rules: Vec<PlannedRule>) -> Plan {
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
fn admit_replay_rules(
    plan: &Plan,
    is_cross_file_by_ord: &BTreeMap<RuleOrdinal, bool>,
    dictionary: &mut Dictionary,
    entries: &mut Vec<LoadEntry>,
) {
    let items = OperatorItems::all();
    let functions = FunctionItems::all();
    let operators = OperatorCatalogService::new(items, InnerOff);
    let compare = CompareService::new(functions, InnerOff);
    let kernels = KernelsService::new(
        &operators,
        compare.clone(),
        ryo_symbols::factory::new(InnerOff),
        InnerOff,
    );
    let lower = ryo_plan::factory::new(LowerParts {
        sessions: ReplayLowerEnv {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: InnerOff,
        },
        expand: {
            let arguments = ryo_plan::factory::new(InnerOff).arguments();
            let parsers = ryo_plan::factory::new((arguments.clone(), InnerOff)).parsers();
            let text =
                ryo_plan::factory::new((arguments.clone(), parsers.clone(), InnerOff)).text_ops();
            let calls = ryo_plan::factory::new((arguments.clone(), parsers, text, InnerOff))
                .operator_calls();
            ryo_plan::factory::new((CatalogService, operators, arguments, calls, InnerOff))
                .expansion()
        },
        kind_check: KindCheckService::new(CatalogService, compare, InnerOff),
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

    let prepare = PrepareService::new(kernels, ryo_symbols::factory::new(InnerOff), InnerOff);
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
                .expect("replay fixture logical program prepares")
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

impl LoadServicePort for ReplayProgramsLoad {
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

        let plan = build_replay_plan(planned_rules);
        admit_replay_rules(&plan, &is_cross_file_by_ord, &mut dictionary, &mut entries);
        let frozen = dictionary_service.freeze(dictionary);
        LoadedRules {
            programs: ryo_programs::programs(frozen, absent, vec![plan], entries),
            refused,
        }
    }
}

/// Run one clean query and require the captured row payload, subject and location.
fn execute_pipeline(
    service: &impl PipelineServicePort,
    fixture: &CorpusFixture,
    root: &Path,
) -> Result<Vec<String>, ReplayError> {
    let mut clean_fixture = fixture.clone();
    clean_fixture
        .rules
        .retain(|rule| !rule.query.contains("???"));
    let req = memory::build_request(&clean_fixture, root, SourceLanguage::Recognized)?;
    let results = service.execute(vec![req]);
    let [result] = results.as_slice() else {
        return Err(ReplayError::new("expected one pipeline result"));
    };
    let report = result
        .as_ref()
        .map_err(|err| ReplayError::new(err.to_string()))?;
    Ok(vec![format_report("query.pipeline", "ok", report)?])
}

/// Share the real memory store so the observer can read exactly what the pipeline kept.
struct ObservedStore<C>(Arc<C>);

impl<C> CacheOutboundPort for ObservedStore<C>
where
    C: CacheOutboundPort,
{
    fn persistence(&self) -> CachePersistence {
        self.0.persistence()
    }
    fn read(&self) -> Result<Kept, CacheError> {
        self.0.read()
    }
    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.0.keep(updates)
    }
}

/// Use a stable logical root and the given file modes, independent of disk or temporary paths.
pub(crate) fn bind_scope<I>(
    fixture: &CorpusFixture,
    kit: I,
) -> (
    impl PipelineServicePort + use<I>,
    Arc<impl CacheOutboundPort + use<I>>,
)
where
    I: Instruments,
{
    let cache = Arc::new(cache_factory::memory(kit.clone()));
    let service = ryo_query::factory::new((
        PipelineParts::<ReplayPipelineEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: ReplayScan::default(),
            cross_file: replay_cross_file(
                ryo_engine::factory::new(kit.clone()).budget(),
                kit.clone(),
                ryo_symbols::factory::new(kit.clone()),
                ryo_language::testing::trees::factory::new(kit.clone()),
            ),
            language: LanguagePortService::new(Languages::default(), kit.clone()),
            load: load_factory::programs(ReplayProgramsLoad, kit.clone()),
            corpus: corpus_factory::memory(
                memory::memory_corpus_files(fixture),
                GivenProjectInventory::default(),
                kit.clone(),
            ),
            path_globs: path_globs_factory::globset(kit.clone()),
            cache: ObservedStore(Arc::clone(&cache)),
            session_report: session_report_factory::off(kit.clone()),
            refusal: refusal_factory::unspanned(kit.clone()),
            scheduler: scheduler_factory::sequential(kit.clone()),
            instruments: kit,
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
    ))
    .pipeline();
    (service, cache)
}

/// Read back the persisted key from this sample's store after executing the query.
fn observed_scope(
    fixture: &CorpusFixture,
    service: &impl PipelineServicePort,
    cache: &impl CacheOutboundPort,
) -> Result<(Vec<String>, String), ReplayError> {
    let report = execute_pipeline(service, fixture, Path::new("corpus"))?;
    let kept = cache
        .read()
        .map_err(|error| ReplayError::new(error.to_string()))?;
    let [entry] = kept.scopes.as_slice() else {
        return Err(ReplayError::new(
            "expected exactly one persisted query scope",
        ));
    };
    let mut key = String::new();
    for byte in entry.key.0 {
        write!(key, "{byte:02x}").map_err(|err| ReplayError::new(err.to_string()))?;
    }
    Ok((report, key))
}

/// Price one scope-key operation and observe the complete persisted key through the cache port.
pub(crate) struct ScopeReplay<const PROJECT: bool>;

impl<S, C, Bind, const PROJECT: bool> ReplayCase<RecordingKit, (RecordingKit, Bind)>
    for ScopeReplay<PROJECT>
where
    S: PipelineServicePort + 'static,
    C: CacheOutboundPort + 'static,
    Bind: FnOnce(&CorpusFixture, ComponentKit) -> (S, Arc<C>),
{
    const OPERATION: OperationId = OperationId::new(if PROJECT {
        "query.project_digest"
    } else {
        "query.scope_key"
    });
    type Prepared = (CorpusFixture, S, Arc<C>);
    type Expected = (Vec<String>, String);
    type Output<'a> = Result<(Vec<String>, String), ReplayError>;

    fn prepare(
        capture: &Capture,
        (kit, bind): (RecordingKit, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = memory::load_corpus(capture)?;
        let report = memory::expected_lines(capture, "query.pipeline\t")?;
        let key = memory::text(capture, "scope-key.capture")?
            .trim_end()
            .to_owned();
        let (service, cache) = bind(
            &fixture,
            kit.at_point(
                <Self as ReplayCase<RecordingKit, (RecordingKit, Bind)>>::OPERATION.into(),
            ),
        );
        Ok(Preparation {
            prepared: (fixture, service, cache),
            expected: (report, key),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        observed_scope(&state.0, &state.1, state.2.as_ref())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok((rows, key)) => {
                memory::matches_rows(checks, "query.pipeline summary", &expected.0, &rows);
                checks.check(
                    "query.persisted scope key",
                    if key == expected.1 {
                        Ok(())
                    } else {
                        Err(ReplayError::new(format!(
                            "expected {}, observed {key}",
                            expected.1
                        )))
                    },
                );
            }
            Err(err) => {
                checks.check(
                    "query.pipeline summary",
                    Err(ReplayError::new(err.to_string())),
                );
                checks.check("query.persisted scope key", Err(err));
            }
        }
    }
}
