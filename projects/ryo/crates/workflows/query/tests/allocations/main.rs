//! DHAT heap-allocation scaling (N vs 4N), zero retained heap leak, and bounded `SessionCache`
//! retention proofs for `ryo_query`.

#![expect(
    clippy::expect_used,
    reason = "integration allocation test fails fast when query setup or execution fails"
)]

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::{
    AnswerWords, ClosedPopulations, CrossFileAnswers, CrossFileEnv, CrossFileError, CrossFileParts,
    CrossFileRun, CrossFileServicePort, CrossFileSink, FileAnswers, FileRead, Handover, Handovers,
    JobRules, MissingContribution, OpenCounters, ProjectInputs, ProjectPopulation, RuleAnswer,
    RuleOutcome, ScanCounters, ScanFile, ScanInputs, ScanResult, ScanServicePort, ScanWorkers,
    SerialSpread, WorkerState,
};
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, LanguageConnection, LanguageError, LanguagePort,
    LinkedNames, ManifestReading, ProjectAnswer, ProjectEntries, ProjectSearchScope, ProjectToRead,
    RootPath, SymbolTableService, ToolMessage, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCall, OperatorCatalogService, Prepare as _,
    PrepareService, RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_operators::{
    prefix::interface::PrefixServicePort, worker::interface::WorkerServicePort as _,
};
use ryo_plan::PassesService;
use ryo_plan::lower::types::LowerParts;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    lower::interface::LowerServicePort as _,
    lower::types::{
        BindingNumber, BindingSlice, EmitSubject, Plan, PlanEmit, PlanRelation, PlannedRule,
        RelationSource, RuleEmit, RuleId, WorkerRule, WrittenText,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    LoadRequest, LoadedRules, RuleCoverage, load::interface::LoadServicePort, programs,
};
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::PipelineEnv;
use ryo_query::inbound::use_cases::query::types::PipelineParts;
use ryo_query::outbound::cache::factory::discard as discard_cache;
use ryo_query::outbound::corpus::factory::memory as memory_corpus;
use ryo_query::outbound::corpus::types::{
    ClosedInventory, ProjectAuthorityInputs, RepositorySource,
};
use ryo_query::outbound::load::factory::programs as programs_load;
use ryo_query::outbound::path_globs::factory::globset as globset_globs;
use ryo_query::outbound::refusal::factory::unspanned as unspanned_refusal;
use ryo_query::outbound::scheduler::factory::sequential as sequential_scheduler;
use ryo_query::outbound::session_report::factory::off as off_session_report;
use ryo_query::{
    CaseSource, Corpus, ExecutablePermission, NamedQuery, QueryApplicability, QueryRequest,
    RequestHosts, SourceLanguage, SourceText,
};
use ryo_symbols::intern::interface::InternServicePort as _;

use ryo_language::FileTrees;
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::types::Relation,
    description::types::{KindVocabularies, RelationName},
};
use ryo_ryoql::{QueryView, RyoQlQuery};
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::{
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, ShapeColumn},
    },
    tables::types::WorkerShare,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

/// Zero-cost measurement kit for DHAT allocation proofs.
#[derive(Clone, Copy, Default)]
struct AllocOff;

impl Instruments for AllocOff {
    type Start = ();
    fn enter(&self, _point: PointName) -> Self::Start {}
    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

#[path = "../support/tables/fake.rs"]
mod fake_store;

use fake_store::{Store as AllocStore, TestTable as AllocAnswers};

/// Worker scratch handle.
struct AllocScratch;

impl WorkerState for AllocScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Deterministic `Scan` emitting one numeric row per scanned file.
#[derive(Clone, Copy, Default)]
struct AllocScan<D>(core::marker::PhantomData<fn() -> D>);

/// Relation projector shared by scan and cross-file workers.
type FixtureProjector<I> =
    ryo_relations::FormService<ryo_relations::RowEncoder<I>, ryo_relations::RowWriterService<I>, I>;

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = AllocOff>> ScanWorkers
    for AllocScan<D>
{
    type Instruments = AllocOff;
    type Store = AllocStore;
    type Host = RequestHosts;
    type Project =
        ProjectPopulation<AllocStore, AllocOff, SymbolTableService, FixtureProjector<AllocOff>, D>;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = AllocScratch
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
        AllocScratch
    }
}

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = AllocOff>> ScanServicePort
    for AllocScan<D>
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
                    rows: AllocAnswers {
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

/// Minimal missing contribution.
#[derive(Clone, Copy, Default)]
struct AllocMissing;

impl MissingContribution for AllocMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

/// Empty `LanguagePort`.
#[derive(Clone, Copy, Default)]
struct AllocLanguage;

impl LanguagePort for AllocLanguage {
    type Instruments = AllocOff;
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
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut ryo_language::ProjectFileRows,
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

/// Minimal `CrossFileServicePort`.
struct AllocCrossFile<Backend>(Backend);

/// Worker types for the real population and handover services.
struct CfEnv<Prefix, B, Trees, D>(std::marker::PhantomData<(Prefix, B, Trees, D)>);
impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = AllocOff>,
> CrossFileEnv for CfEnv<Prefix, B, Trees, D>
{
    type Dictionaries = D;
    type Trees = Trees;
    type Language = AllocLanguage;
    type Stores = AllocStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<AllocOff>;
    type Symbols = SymbolTableService;
    type Projector = FixtureProjector<AllocOff>;
    type Run = RunService<
        KernelsService<CompareService<AllocOff>, AllocOff, D>,
        StopsService<AllocOff, Prefix>,
        AllocOff,
    >;
    type Locate = Trees::Locate;
    type Spread = SerialSpread<AllocOff>;
    type Budget = B;
    type Missing = AllocMissing;
    type Instruments = AllocOff;
}
/// Bind the population and handover worker to the selected tree lookup.
fn alloc_cross_file<B, Trees, D>(
    budget: B,
    dictionaries: D,
    trees: Trees,
) -> AllocCrossFile<
    impl CrossFileServicePort<
        Instruments = AllocOff,
        Stores = AllocStore,
        Store = AllocStore,
        Dictionaries = D,
        Host = RequestHosts,
        Symbols = SymbolTableService,
        Projector = FixtureProjector<AllocOff>,
    >,
>
where
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = AllocOff>,
{
    AllocCrossFile(
        ryo_engine::factory::new({
            let sources = ryo_engine::ProjectSourceParts {
                language: std::sync::Arc::new(AllocLanguage),
                stores: std::sync::Arc::new(AllocStore),
                catalog: std::sync::Arc::new(CatalogService),
                symbols: std::sync::Arc::new(SymbolTableService),
                dictionaries,
                instruments: AllocOff,
            };
            let population = ryo_engine::factory::new(ryo_engine::PopulationParts {
                sources: sources.clone(),
                description: DescriptionService,
                projector: ryo_relations::FormService::new(
                    ryo_relations::RowEncoder::new(AllocOff),
                    ryo_relations::RowWriterService::new(AllocOff),
                    AllocOff,
                ),
            })
            .population();
            CrossFileParts::<CfEnv<_, _, _, _>, _> {
                population,
                operators: OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    AllocOff,
                ),
                run: RunService::new(
                    KernelsService::new(
                        &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), AllocOff),
                        CompareService::new(ryo_operators::FunctionItems::all(), AllocOff),
                        sources.dictionaries.clone(),
                        AllocOff,
                    ),
                    StopsService::new(
                        ryo_operators::FunctionItems::all(),
                        ryo_operators::factory::new(AllocOff, trees.lookup().clone()).prefix(),
                        AllocOff,
                    ),
                    AllocOff,
                ),
                locate: trees.locate(),
                spread: SerialSpread::new(AllocOff),
                budget,
                missing: AllocMissing,
                trees,
                sources,
            }
        })
        .cross_file(),
    )
}

impl<D, Backend> CrossFileServicePort for AllocCrossFile<Backend>
where
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = AllocOff>,
    Backend: CrossFileServicePort<
            Instruments = AllocOff,
            Stores = AllocStore,
            Store = AllocStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<AllocOff>,
        >,
{
    type Stores = AllocStore;
    type Dictionaries = D;
    type Store = AllocStore;
    type Host = RequestHosts;
    type Instruments = AllocOff;
    type Symbols = SymbolTableService;
    type Projector = FixtureProjector<Self::Instruments>;

    fn project_population<O>(
        &self,
        _programs: &ryo_programs::Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<
        AllocStore,
        AllocOff,
        SymbolTableService,
        Self::Projector,
        Self::Dictionaries,
    >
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
        _run: CrossFileRun<'_, Self::Host, O>,
        _handed: Handovers<Self::Store>,
        _retained: &mut ClosedPopulations<AllocAnswers>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject + ryo_engine::CrossFileSource,
    {
        Ok(CrossFileAnswers {
            rules: Vec::new(),
            unread: Box::new([]),
            dependencies: Vec::new(),
        })
    }
}

/// Lowering environment for allocation tests.
struct AllocLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<AllocOff>,
    /// Recorder for merge and normalization.
    instruments: AllocOff,
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for AllocLowerEnv {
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

fn build_alloc_lower() -> impl ryo_plan::lower::interface::LowerServicePort {
    ryo_plan::factory::new(LowerParts {
        sessions: AllocLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), AllocOff),
            instruments: AllocOff,
        },
        expand: {
            let arguments = ArgumentsService::new(AllocOff);
            let parsers = ParsersService::new(arguments.clone(), AllocOff);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), AllocOff);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, AllocOff);
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), AllocOff),
                arguments,
                calls,
                AllocOff,
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), AllocOff),
            AllocOff,
        ),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(AllocOff),
            ryo_plan::factory::new(AllocOff).sessions(),
        ))
        .typing(),
        passes: PassesService::new(AllocOff),
        partition: ryo_plan::factory::new(AllocOff).partition(),
        instruments: AllocOff,
    })
    .lower()
}

/// `ryo_programs::load::interface::LoadServicePort` implementation for allocation tests.
#[derive(Clone, Copy, Default)]
struct AllocProgramsLoad;

impl LoadServicePort for AllocProgramsLoad {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let lower = build_alloc_lower();
        let prepare = PrepareService::new(
            KernelsService::new(
                &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), AllocOff),
                CompareService::new(ryo_operators::FunctionItems::all(), AllocOff),
                ryo_symbols::factory::new(AllocOff),
                AllocOff,
            ),
            ryo_symbols::factory::new(AllocOff),
            AllocOff,
        );
        let dictionary_service = ryo_symbols::factory::new(AllocOff);
        let mut dictionary = dictionary_service.layer(&FrozenDictionary::default());
        let _empty = dictionary_service.intern(&mut dictionary, TextBytes::from(&[][..]));
        let absent = dictionary_service.reserve(&mut dictionary, TextBytes::from(&[][..]));
        let mut planned_rules = Vec::new();
        for pack in request.packs {
            for rule in pack.rules {
                planned_rules.push(PlannedRule {
                    rule: rule.ordinal,
                    steps: vec![OperatorCall::Base(RelationInput::from(0_u32))],
                    emit: RuleEmit::Written(PlanEmit {
                        step: StepNumber::from(0_usize),
                        subject: EmitSubject::from("lines".to_owned()),
                        key: vec![ColumnName::from("lines".to_owned())],
                        subject_column: ColumnNumber::from(0_u32),
                    }),
                    cut: RuleCut::FileLocal,
                    slice: RuleSlice::Unsliced,
                    scopes: vec![StepScope::PerFile],
                });
            }
        }
        let plan = Plan {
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
        };
        let mut entries = Vec::with_capacity(plan.rules.len());
        for planned in &plan.rules {
            let worker = [WorkerRule {
                rule: planned.rule,
                given: Vec::new(),
                binding: BindingNumber(Count::from(0_usize)),
                slice: BindingSlice::Ordinary,
            }];
            let prepared = lower.logical(&plan, &worker, |logical, _| {
                prepare
                    .prepare(logical, &[], &mut dictionary)
                    .expect("alloc program prepares")
            });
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
                            emit: StepScope::PerFile,
                            frontiers: Box::new([]),
                            reads: Box::new([]),
                            negative_file: Box::new([]),
                            negative_project: Box::new([]),
                        },
                    )],
                }),
            });
        }
        let frozen = dictionary_service.freeze(dictionary);
        LoadedRules {
            programs: programs(frozen, absent, vec![plan], entries),
            refused: Vec::new(),
        }
    }
}

/// Generic `PipelineEnv` for DHAT allocation tests.
struct AllocQueryEnv<Coordinator, D, Ca, Co, L, P, R, Sc, Sr> {
    dictionaries: core::marker::PhantomData<(Coordinator, D)>,
    /// Phantom marker.
    _marker: core::marker::PhantomData<(Ca, Co, L, P, R, Sc, Sr)>,
}

impl<
    Coordinator: CrossFileServicePort<
            Instruments = AllocOff,
            Stores = AllocStore,
            Store = AllocStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<AllocOff>,
        >,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = AllocOff>,
    Ca,
    Co,
    L,
    P,
    R,
    Sc,
    Sr,
> PipelineEnv for AllocQueryEnv<Coordinator, D, Ca, Co, L, P, R, Sc, Sr>
where
    Ca: ryo_query::CacheOutboundPort,
    Co: ryo_query::CorpusOutboundPort,
    L: ryo_query::LoadOutboundPort,
    P: ryo_query::PathGlobsOutboundPort,
    R: ryo_query::RefusalOutboundPort,
    Sc: ryo_query::SchedulerOutboundPort,
    Sr: ryo_query::SessionReportOutboundPort,
{
    type CrossFile = Coordinator;
    type Scan = AllocScan<D>;
    type Language = AllocLanguage;
    type Load = L;
    type Corpus = Co;
    type PathGlobs = P;
    type Cache = Ca;
    type SessionReport = Sr;
    type Refusal = R;
    type Scheduler = Sc;
    type Instruments = AllocOff;
}

/// Heap delta observed across a batch while `batch` stays alive across `before` and `after`.
struct BatchDelta {
    /// Total bytes allocated during the measured window.
    bytes: u64,
    /// Total heap blocks allocated during the measured window.
    blocks: u64,
    /// Retained live bytes before the measured window.
    before_bytes: usize,
    /// Retained live bytes after the measured window.
    after_bytes: usize,
    /// Retained live blocks before the measured window.
    before_blocks: usize,
    /// Retained live blocks after the measured window.
    after_blocks: usize,
}

/// Builds one query request containing `rule_count` distinct rules (prefixed with `rule_prefix`)
/// over `file_count` distinct in-memory files.
fn build_request(rule_prefix: &str, rule_count: usize, file_count: usize) -> QueryRequest {
    let query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    ))
    .expect("query parses");
    let mut rules = BTreeMap::new();
    for rule_idx in 0_usize..rule_count {
        let id = RuleId::try_from(WrittenText::from(format!("{rule_prefix}_{rule_idx:02}")))
            .expect("rule id");
        let _prev = rules.insert(
            id,
            NamedQuery {
                observations: Vec::new(),
                query: query.clone(),
                applicability: QueryApplicability::Always,
                parameters: BTreeMap::new(),
                include: Vec::new(),
                exclude: Vec::new(),
            },
        );
    }
    let sources = (0_usize..file_count)
        .map(|file_idx| CaseSource {
            path: FilePath::from(format!("dir_{rule_prefix}/file_{file_idx:03}.txt")),
            text: SourceText::from(format!("payload-{rule_prefix}-{file_idx:03}-content")),
            executable: ExecutablePermission::PosixNotExecutable,
        })
        .collect();
    QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: PathBuf::from("/repo"),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Given(sources),
        beside: Vec::new(),
    }
}

/// Measures `use_case.query` heap allocations for a single pre-built `request` with NO
/// `request.clone()` inside the measured DHAT window.
fn measure_owned_request(
    use_case: &impl QueryUseCase,
    request: QueryRequest,
    expected_rows: usize,
) -> BatchDelta {
    let before = dhat::HeapStats::get();
    let mut results = use_case.query(vec![request]);
    let report = results
        .pop()
        .expect("one result per request")
        .expect("allocation query succeeds");
    assert_eq!(
        report.rows.len(),
        expected_rows,
        "query must emit expected rows"
    );
    drop(report);
    drop(results);
    let after = dhat::HeapStats::get();
    BatchDelta {
        bytes: after.total_bytes.saturating_sub(before.total_bytes),
        blocks: after.total_blocks.saturating_sub(before.total_blocks),
        before_bytes: before.curr_bytes,
        after_bytes: after.curr_bytes,
        before_blocks: before.curr_blocks,
        after_blocks: after.curr_blocks,
    }
}

/// Measures retained live heap delta across constructing, running, and dropping `requests`
/// so `after_bytes - before_bytes` measures exact net heap retained by `use_case`.
fn measure_retained_delta(
    use_case: &impl QueryUseCase,
    make_requests: impl FnOnce() -> Vec<QueryRequest>,
) -> BatchDelta {
    let before = dhat::HeapStats::get();
    for request in make_requests() {
        let mut results = use_case.query(vec![request]);
        let report = results
            .pop()
            .expect("one result per request")
            .expect("allocation query succeeds");
        assert!(
            !report.rows.is_empty(),
            "query must emit at least one row per file"
        );
        drop(report);
        drop(results);
    }
    let after = dhat::HeapStats::get();
    BatchDelta {
        bytes: after.total_bytes.saturating_sub(before.total_bytes),
        blocks: after.total_blocks.saturating_sub(before.total_blocks),
        before_bytes: before.curr_bytes,
        after_bytes: after.curr_bytes,
        before_blocks: before.curr_blocks,
        after_blocks: after.curr_blocks,
    }
}

/// Verifies zero-leak warm execution and bounded `SessionCache` eviction past 64 scopes.
fn assert_zero_leak_and_bounded_session_cache<U>(use_case: &U)
where
    U: QueryUseCase,
{
    // 3. Exact zero-leak proof on warmed runs (construct + run + drop leaves curr_bytes identical).
    let zero_leak = measure_retained_delta(use_case, || {
        std::iter::repeat_with(|| build_request("files_scale", 1_usize, 8_usize))
            .take(8_usize)
            .collect()
    });
    assert_eq!(
        zero_leak.after_bytes, zero_leak.before_bytes,
        "warmed query must retain zero live heap bytes"
    );
    assert_eq!(
        zero_leak.after_blocks, zero_leak.before_blocks,
        "warmed query must retain zero live heap blocks"
    );

    // 4. Bounded SessionCache proof: filling 64 distinct scopes genuinely grows retained bytes,
    //    and 32 more distinct scopes (64..96) evict cleanly with zero additional retained heap.
    let fill = measure_retained_delta(use_case, || {
        (0_usize..64_usize)
            .map(|idx| build_request(&format!("scope_{idx:03}"), 1_usize, 1_usize))
            .collect()
    });
    assert!(
        fill.after_bytes > fill.before_bytes,
        "populating 64 distinct SessionCache scopes must genuinely retain cache bytes: before={}, after={}",
        fill.before_bytes,
        fill.after_bytes
    );
    let overflow = measure_retained_delta(use_case, || {
        (64_usize..96_usize)
            .map(|idx| build_request(&format!("scope_{idx:03}"), 1_usize, 1_usize))
            .collect()
    });
    assert_eq!(
        overflow.after_bytes, overflow.before_bytes,
        "SessionCache eviction past SESSION_CACHE (64) must retain zero extra bytes"
    );
    assert_eq!(
        overflow.after_blocks, overflow.before_blocks,
        "SessionCache eviction past SESSION_CACHE (64) must retain zero extra blocks"
    );
}

#[test]
fn query_allocations_scale_linearly_n_vs_4n_and_session_cache_stays_bounded() {
    let _profiler = dhat::Profiler::builder().testing().build();

    let use_case =
        ryo_query::factory::new(PipelineParts::<AllocQueryEnv<_, _, _, _, _, _, _, _, _>> {
            scan: AllocScan(core::marker::PhantomData),
            cross_file: alloc_cross_file(
                ryo_engine::factory::new(AllocOff).budget(),
                ryo_symbols::factory::new(AllocOff),
                ryo_language::testing::trees::factory::new(AllocOff),
            ),
            language: AllocLanguage,
            load: programs_load(AllocProgramsLoad, AllocOff),
            corpus: memory_corpus(Vec::new(), GivenProjectInventory::default(), AllocOff),
            path_globs: globset_globs(AllocOff),
            cache: discard_cache(AllocOff),
            session_report: off_session_report(AllocOff),
            refusal: unspanned_refusal(AllocOff),
            scheduler: sequential_scheduler(AllocOff),
            instruments: AllocOff,
        })
        .bind_findings();

    // Warm up SessionCache entries for both scaling shapes and any one-time allocator setup.
    let _warm_files = measure_owned_request(
        &use_case,
        build_request("files_scale", 1_usize, 1_usize),
        1_usize,
    );
    let _warm_r1 = measure_owned_request(
        &use_case,
        build_request("rules_one", 1_usize, 1_usize),
        1_usize,
    );
    let _warm_r4 = measure_owned_request(
        &use_case,
        build_request("rules_four", 4_usize, 1_usize),
        4_usize,
    );

    // 1. File-count scaling (16 vs 64 files, 1 rule): pre-built BEFORE HeapStats::get() with no clone().
    let req_16_files = build_request("files_scale", 1_usize, 16_usize);
    let req_64_files = build_request("files_scale", 1_usize, 64_usize);
    let small_files = measure_owned_request(&use_case, req_16_files, 16_usize);
    let quad_files = measure_owned_request(&use_case, req_64_files, 64_usize);

    assert!(
        small_files.bytes > 0_u64 && small_files.blocks > 0_u64,
        "expected measurable allocations for 16 files"
    );
    assert!(
        quad_files.bytes >= small_files.bytes * 2_u64,
        "file-count bytes scaled sublinearly: 16={}, 64={}",
        small_files.bytes,
        quad_files.bytes
    );
    assert!(
        quad_files.bytes * 2_u64 <= small_files.bytes * 9_u64,
        "file-count bytes grew superlinearly: 16={}, 64={}",
        small_files.bytes,
        quad_files.bytes
    );
    assert!(
        quad_files.blocks >= small_files.blocks * 2_u64,
        "file-count blocks scaled sublinearly: 16={}, 64={}",
        small_files.blocks,
        quad_files.blocks
    );
    assert!(
        quad_files.blocks * 2_u64 <= small_files.blocks * 9_u64,
        "file-count blocks grew superlinearly: 16={}, 64={}",
        small_files.blocks,
        quad_files.blocks
    );

    // 2. Rule-count scaling (1 vs 4 rules over 16 files): pre-built BEFORE HeapStats::get().
    let req_1_rule = build_request("rules_one", 1_usize, 16_usize);
    let req_4_rules = build_request("rules_four", 4_usize, 16_usize);
    let small_rules = measure_owned_request(&use_case, req_1_rule, 16_usize);
    let quad_rules = measure_owned_request(&use_case, req_4_rules, 64_usize);

    assert!(
        quad_rules.bytes > small_rules.bytes,
        "4 rules must allocate more bytes than 1 rule: 1={}, 4={}",
        small_rules.bytes,
        quad_rules.bytes
    );
    assert!(
        quad_rules.bytes * 2_u64 <= small_rules.bytes * 9_u64,
        "rule-count bytes grew superlinearly: 1={}, 4={}",
        small_rules.bytes,
        quad_rules.bytes
    );
    assert!(
        quad_rules.blocks * 2_u64 <= small_rules.blocks * 9_u64,
        "rule-count blocks grew superlinearly: 1={}, 4={}",
        small_rules.blocks,
        quad_rules.blocks
    );

    assert_zero_leak_and_bounded_session_cache(&use_case);
}
