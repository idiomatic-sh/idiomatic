//! Replay the `pipeline` application service across all four corpora.

use crate::fake_store::{Store as ReplayStore, TestTable as ReplayAnswers};
use crate::outbound::corpus::memory::{
    CorpusFixture, InnerOff, build_request, expected_lines, format_report, load_corpus,
    matches_rows, materialize_corpus, memory_corpus_files,
};
use instrumentation::Instruments;
use ryo_engine::{
    AnswerWords, ClosedPopulations, CrossFile, CrossFileAnswer, CrossFileAnswers, CrossFileEnv,
    CrossFileError, CrossFileParts, CrossFileRun, CrossFileService, CrossFileSink, FileAnswers,
    FileRead, Handover, Handovers, JobRules, MissingContribution, OpenCounters, ProjectInputs,
    ProjectPopulation, RuleAnswer, RuleOutcome, Scan, ScanCounters, ScanFile, ScanInputs,
    ScanResult, ScanWorkers, SerialSpread, UnboundedBudget, WorkerState,
};
use ryo_language::FileTrees;
use ryo_language::{
    FilePath, FileProject, LanguagePortService, Languages, RootPath, SymbolTableService,
    ToolMessage,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCall, OperatorCatalogService, Prepare as _,
    PrepareService, RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_plan::{
    ArgumentsService, ExpansionService, KindCheckService, LowerEnv, LowerParts, OperatorsService,
    ParsersService, PartitionService, PassesService, TextOpsService, TypingService,
    factory::QuerySessions,
    lower::interface::Lower as _,
    lower::types::{
        BindingNumber, BindingSlice, EmitSubject, Plan, PlanEmit, PlanRelation, PlannedRule,
        RelationSource, RuleEmit, WorkerRule,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    LoadRequest, LoadedRules, Programs, RefusedRule, RuleCoverage, RuleRefusal,
    load::interface::LoadServicePort, programs,
};
use ryo_query::PipelineServicePort;
use ryo_query::domain::admit::types::SourceLanguage;
use ryo_query::domain::route::types::RequestHosts;
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::query::types::PipelineEnv;
use ryo_query::inbound::use_cases::query::types::PipelineParts;
use ryo_query::outbound::cache::errors::CacheError;
use ryo_query::outbound::cache::factory::memory as memory_cache;
use ryo_query::outbound::cache::interface::CacheOutboundPort;
use ryo_query::outbound::cache::types::{CachePersistence, Kept};
use ryo_query::outbound::corpus::factory::{ignore as ignore_corpus, memory as memory_corpus};
use ryo_query::outbound::corpus::interface::CorpusOutboundPort;
use ryo_query::outbound::corpus::types::SkippedDirectories;
use ryo_query::outbound::load::factory::programs as programs_load;
use ryo_query::outbound::load::interface::LoadOutboundPort;
use ryo_query::outbound::path_globs::factory::globset as globset_globs;
use ryo_query::outbound::path_globs::interface::PathGlobsOutboundPort;
use ryo_query::outbound::refusal::factory::unspanned as unspanned_refusal;
use ryo_query::outbound::refusal::interface::RefusalOutboundPort;
use ryo_query::outbound::scheduler::factory::sequential as sequential_scheduler;
use ryo_query::outbound::scheduler::interface::SchedulerOutboundPort;
use ryo_query::outbound::session_report::factory::off as off_report;
use ryo_query::outbound::session_report::interface::SessionReportOutboundPort;
use ryo_relations::{
    CatalogService, DescriptionService, TermsService, catalog::types::Relation,
    cells::service::RowEncoder, description::types::RelationName, form::service::FormService,
    row_writer::service::RowWriterService,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_ryoql::RuleText;
use ryo_symbols::{
    intern::interface::InternServicePort as Dictionaries,
    lookup::types::{FrozenDictionary, TextBytes, TextId},
};
use ryo_table::{
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, ShapeColumn},
    },
    tables::types::WorkerShare,
};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::TempDir;

/// Grouped phantom marker for [`ReplayPipelineEnv`].
type PipelineEnvMarker<L, C, G, K, R, F, S, I> =
    PhantomData<(fn() -> (L, C, G, K), fn() -> (R, F, S, I))>;

/// Concrete `PipelineEnv` wiring replay doubles and real adapters.
struct ReplayPipelineEnv<Trees, D, L, C, G, K, R, F, S, I>(
    PipelineEnvMarker<L, C, G, K, R, F, S, I>,
    PhantomData<fn() -> (Trees, D)>,
);

impl<Trees: FileTrees, D: Dictionaries<Instruments = I>, L, C, G, K, R, F, S, I> PipelineEnv
    for ReplayPipelineEnv<Trees, D, L, C, G, K, R, F, S, I>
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
    type Scan = ReplayScan<Trees, I, D>;
    type CrossFile = ReplayCrossFile<Trees, I, D>;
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
pub(crate) struct PipelineState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Materialized repository directory.
    repo_dir: TempDir,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `PipelineService::execute`.
pub(crate) struct PipelineReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for PipelineReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.pipeline");
    type Prepared = PipelineState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.pipeline\t")?;
        let repo_dir = materialize_corpus(&fixture)?;
        Ok(Preparation {
            prepared: PipelineState {
                fixture,
                repo_dir,
                kit,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let root_str = state.repo_dir.path().to_string_lossy().into_owned();
        let service = ryo_query::factory::new((
            PipelineParts::<ReplayPipelineEnv<_, _, _, _, _, _, _, _, _, _>> {
                scan: ReplayScan::default(),
                cross_file: ReplayCrossFile::new(
                    state.kit.clone(),
                    ryo_symbols::factory::new(state.kit.clone()),
                    ryo_language::testing::trees::factory::new(state.kit.clone()),
                ),
                language: LanguagePortService::new(Languages::default(), state.kit.clone()),
                load: programs_load(ReplayProgramsLoad, state.kit.clone()),
                corpus: ignore_corpus(
                    RootPath::from(root_str),
                    Vec::new(),
                    SkippedDirectories::default(),
                    state.kit.clone(),
                ),
                path_globs: globset_globs(state.kit.clone()),
                cache: memory_cache(state.kit.clone()),
                session_report: off_report(state.kit.clone()),
                refusal: unspanned_refusal(state.kit.clone()),
                scheduler: sequential_scheduler(state.kit.clone()),
                instruments: state.kit.clone(),
            },
            ryo_engine::RowKeeping::OnePerKey,
            ryo_query::application::pipeline::types::UnclaimedPolicy::Ignore,
        ))
        .pipeline();
        execute_pipeline(&service, &state.fixture, state.repo_dir.path())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.pipeline summary", expected, &rows),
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
pub(crate) struct ReplayScan<Trees, I, D> {
    /// Selects the worker type without owning a recorder.
    pub(crate) kit: PhantomData<(Trees, I, D)>,
    /// Total number of per-file `scan` calls performed.
    pub(crate) calls: Arc<AtomicUsize>,
}

impl<Trees, I, D> Default for ReplayScan<Trees, I, D> {
    fn default() -> Self {
        Self {
            kit: PhantomData,
            calls: Arc::default(),
        }
    }
}

impl<Trees: FileTrees, I: Instruments, D: Dictionaries<Instruments = I>> ScanWorkers
    for ReplayScan<Trees, I, D>
{
    type Instruments = I;
    type Locate = Trees::Locate;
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

impl<Trees: FileTrees, I: Instruments, D: Dictionaries<Instruments = I>> Scan
    for ReplayScan<Trees, I, D>
{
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

/// Internal `CrossFileEnv` used by [`ReplayCrossFile::project_population`].
struct CfEnv<Trees, I, D>(PhantomData<(Trees, I, D)>);

/// Keep the replay and its backend on the same row representation.
type ReplayProjector<I> = FormService<RowEncoder<I>, RowWriterService<I>, I>;

impl<Trees: FileTrees, I: Instruments, D: Dictionaries<Instruments = I>> CrossFileEnv
    for CfEnv<Trees, I, D>
{
    type Trees = Trees;
    type Dictionaries = D;
    type Language = LanguagePortService<I>;
    type Stores = ReplayStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<I>;
    type Populations = ryo_engine::ProjectPopulationFactory<
        ryo_engine::ProjectPopulationService<
            Self::Language,
            Self::Stores,
            Self::Catalog,
            Self::Description,
            Self::Symbols,
            Self::Instruments,
            Self::Projector,
            Self::Dictionaries,
        >,
    >;
    type Symbols = SymbolTableService;
    type Projector = ReplayProjector<I>;
    type Run = RunService<KernelsService<CompareService<I>, I, D>, StopsService<I>, I>;
    type Locate = Trees::Locate;
    type Spread = SerialSpread<I>;
    type Budget = UnboundedBudget<I>;
    type Missing = ReplayMissing;
    type Instruments = I;
}

/// Fake `CrossFile` returning one cross-file answer per closed rule.
pub(crate) struct ReplayCrossFile<
    Trees: FileTrees,
    I: Instruments,
    D: Dictionaries<Instruments = I>,
>(CrossFileService<CfEnv<Trees, I, D>>);

impl<Trees: FileTrees, I: Instruments, D: Dictionaries<Instruments = I>>
    ReplayCrossFile<Trees, I, D>
{
    /// Uses the same worker factories for population and handover.
    pub(crate) fn new(kit: I, dictionaries: D, trees: Trees) -> Self {
        let items = ryo_operators::OperatorItems::all();
        let functions = ryo_operators::FunctionItems::all();
        let compare = CompareService::new(functions.clone(), kit.clone());
        let operators = OperatorCatalogService::new(items, kit.clone());
        let kernels = KernelsService::new(&operators, compare, dictionaries.clone(), kit.clone());
        let stops = StopsService::new(functions, kit.clone());
        Self(CrossFileService::new(
            CrossFileParts::<CfEnv<Trees, I, D>> {
                language: LanguagePortService::new(Languages::default(), kit.clone()),
                stores: ReplayStore,
                catalog: CatalogService,
                description: DescriptionService,
                operators,
                populations: ryo_engine::ProjectPopulationFactory::default(),
                symbols: SymbolTableService,
                run: RunService::new(kernels, stops, kit.clone()),
                locate: trees.locate(),
                spread: SerialSpread::new(kit.clone()),
                budget: UnboundedBudget::new(kit.clone()),
                missing: ReplayMissing,
                projector: FormService::new(
                    RowEncoder::new(kit.clone()),
                    RowWriterService::new(kit.clone()),
                    kit.clone(),
                ),
                trees,
                dictionaries,
                instruments: kit,
            },
        ))
    }
}

impl<Trees: FileTrees, I: Instruments, D: Dictionaries<Instruments = I>> CrossFile
    for ReplayCrossFile<Trees, I, D>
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
        let empty = programs(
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
        absent: ryo_engine::AbsentWord,
        vocabularies: &[ryo_engine::TransferVocabulary<'_>],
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
        O: FileProject + ryo_engine::CrossFileSource,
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

/// Zero-cost `LowerEnv` for [`ReplayProgramsLoad`].
struct ReplayLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<InnerOff>,
    /// Recorder for merge and normalization.
    instruments: InnerOff,
}

/// Argument reader shared by the replay parsers.
type Arguments = ArgumentsService<InnerOff>;
/// Parsers selected by the replay composition root.
type Parsers = ParsersService<Arguments, InnerOff>;
/// Call lowering assembled from the replay readers.
type Calls =
    OperatorsService<Arguments, Parsers, TextOpsService<Arguments, Parsers, InnerOff>, InnerOff>;

impl LowerEnv for ReplayLowerEnv {
    type Expand = ExpansionService<
        CatalogService,
        OperatorCatalogService<InnerOff>,
        Arguments,
        Calls,
        InnerOff,
    >;
    type KindCheck = KindCheckService<CatalogService, CompareService<InnerOff>, InnerOff>;
    type Typing =
        TypingService<CatalogService, DescriptionService, TermsService, QuerySessions<InnerOff>>;
    type Passes = PassesService<InnerOff>;
    type Partition = PartitionService<InnerOff>;
    type Instruments = InnerOff;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for ReplayLowerEnv {
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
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
    dictionary: &mut ryo_symbols::intern::types::Dictionary,
    entries: &mut Vec<LoadEntry>,
) {
    let items = ryo_operators::OperatorItems::all();
    let functions = ryo_operators::FunctionItems::all();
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
            let arguments = ArgumentsService::new(InnerOff);
            let parsers = ParsersService::new(arguments.clone(), InnerOff);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), InnerOff);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, InnerOff);
            ExpansionService::new(CatalogService, operators, arguments, calls, InnerOff)
        },
        kind_check: KindCheckService::new(CatalogService, compare, InnerOff),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            QuerySessions(InnerOff),
        ))
        .typing(),
        passes: PassesService::new(InnerOff),
        partition: PartitionService::new(InnerOff),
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
            programs: programs(frozen, absent, vec![plan], entries),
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
    let req = build_request(&clean_fixture, root, SourceLanguage::Recognized)?;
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
fn observed_scope<I>(fixture: &CorpusFixture, kit: I) -> Result<(Vec<String>, String), ReplayError>
where
    I: Instruments,
{
    let cache = Arc::new(memory_cache(kit.clone()));
    let service = ryo_query::factory::new((
        PipelineParts::<ReplayPipelineEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: ReplayScan::default(),
            cross_file: ReplayCrossFile::new(
                kit.clone(),
                ryo_symbols::factory::new(kit.clone()),
                ryo_language::testing::trees::factory::new(kit.clone()),
            ),
            language: LanguagePortService::new(Languages::default(), kit.clone()),
            load: programs_load(ReplayProgramsLoad, kit.clone()),
            corpus: memory_corpus(
                memory_corpus_files(fixture),
                ryo_language::GivenProjectInventory::default(),
                kit.clone(),
            ),
            path_globs: globset_globs(kit.clone()),
            cache: ObservedStore(Arc::clone(&cache)),
            session_report: off_report(kit.clone()),
            refusal: unspanned_refusal(kit.clone()),
            scheduler: sequential_scheduler(kit.clone()),
            instruments: kit,
        },
        ryo_engine::RowKeeping::OnePerKey,
        ryo_query::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();
    let report = execute_pipeline(&service, fixture, Path::new("corpus"))?;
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
        use std::fmt::Write as _;
        write!(key, "{byte:02x}").map_err(|err| ReplayError::new(err.to_string()))?;
    }
    Ok((report, key))
}

/// Price one scope-key operation and observe the complete persisted key through the cache port.
pub(crate) struct ScopeReplay<const PROJECT: bool>;

impl<const PROJECT: bool> ReplayCase<RecordingKit> for ScopeReplay<PROJECT> {
    const OPERATION: OperationId = OperationId::new(if PROJECT {
        "query.project_digest"
    } else {
        "query.scope_key"
    });
    type Prepared = (CorpusFixture, ComponentKit);
    type Expected = (Vec<String>, String);
    type Output<'a> = Result<(Vec<String>, String), ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let report = expected_lines(capture, "query.pipeline\t")?;
        let key = crate::outbound::corpus::memory::text(capture, "scope-key.capture")?
            .trim_end()
            .to_owned();
        Ok(Preparation {
            prepared: (fixture, kit.at_point(Self::OPERATION.into())),
            expected: (report, key),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        observed_scope(&state.0, state.1.clone())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok((rows, key)) => {
                matches_rows(checks, "query.pipeline summary", &expected.0, &rows);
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
