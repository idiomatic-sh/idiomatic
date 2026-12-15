//! Acceptance runner for `ryo_query` (`query` and `rows`) Cucumber features.

#![expect(
    clippy::shadow_unrelated,
    reason = "bdd-runner template fixes the exact function tokens"
)]

use instrumentation::recording::Recorder;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_engine::{
    AnswerWords, ClosedPopulations, CrossFileAnswers, CrossFileEnv, CrossFileError, CrossFileParts,
    CrossFileRun, CrossFileServicePort, CrossFileSink, FileAnswers, FileRead, Handover, Handovers,
    JobRules, MissingContribution, OpenCounters, PartialCause, PartialRead, PartialRelation,
    ProjectInputs, ProjectPopulation, RuleAnswer, RuleOutcome, ScanCounters, ScanFile, ScanInputs,
    ScanResult, ScanServicePort, ScanWorkers, SerialSpread, WorkerState,
};
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, LanguageConnection, LanguageError, LanguagePort,
    LinkedNames, ManifestReading, ObservedEntryState, ProjectAnswer, ProjectEntries,
    ProjectSearchScope, ProjectToRead, RootPath, SymbolTableService, ToolMessage, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCall, OperatorCatalogService, PrepareService,
    RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_operators::{
    prefix::interface::PrefixServicePort, worker::interface::WorkerServicePort as _,
};
use ryo_plan::PassesService;
use ryo_plan::lower::types::LowerParts;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    lower::types::{
        BindingNumber, BindingSlice, EmitSubject, Plan, PlanEmit, PlanRelation, PlannedRule,
        RelationSource, RuleEmit, RuleId, WorkerRule, WrittenText,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    LoadedRules, RefusedRule, RuleCoverage, RuleRefusal, programs,
};
use ryo_query::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::PipelineEnv;
use ryo_query::inbound::use_cases::query::types::PipelineParts;
use ryo_query::inbound::use_cases::rows::interface::RowsUseCase as _;
use ryo_query::inbound::use_cases::rows::types::RowsEnv;
use ryo_query::inbound::use_cases::rows::types::RowsPorts;
use ryo_query::outbound::cache::types::{Kept, KeptEntry, KeptKey, KeptScope};
use ryo_query::outbound::corpus::types::{
    CorpusEntry, CorpusInput, CorpusInventory, FileOrigin, FileSize, FileStat, FileVersion,
    OriginatingRoot, OwnedCorpusEntry, OwnedFileBytes, RootState, Stamp, StampedEntry,
};
use ryo_query::outbound::load::types::LoadGroups;
use ryo_query::{
    CacheError, CacheOutboundPort, CaseSource, ClosedInventory, Corpus, CorpusError, CorpusFile,
    CorpusListing, CorpusOutboundPort, ExecutablePermission, Glob, GlobPathOrdinal, Heading,
    JobNumber, LoadOutboundPort, MemoryBytes, MemoryError, MemoryOutboundPort, NamedQuery,
    PathGlobsError, PathGlobsOutboundPort, ProjectAuthorityInputs, QueryApplicability, QueryError,
    QueryHeadingsError, QueryHeadingsOutboundPort, QueryReport, QueryRequest, ReadFailure, Refusal,
    RefusalOutboundPort, RepositorySource, RequestHosts, RoundTally, RowLimit, RowsError,
    RunReport, RunRequest, SchedulerError, SchedulerOutboundPort, SessionReportOutboundPort,
    SourceLanguage, SourceText, Spread,
};
use ryo_symbols::intern::interface::InternServicePort as _;

use ryo_language::FileTrees;
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::types::Relation,
    description::types::{HostedRelation, KindVocabularies, RelationName},
    row_writer::types::Missing,
};
use ryo_ryoql::{QueryView, RuleText, RyoQlQuery};
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::{
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, ShapeColumn},
    },
    tables::types::WorkerShare,
};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

#[path = "../src/inbound/use_cases/query/acceptance.rs"]
mod query;

#[path = "../src/inbound/use_cases/rows/acceptance.rs"]
mod rows;

/// Scripted per-file scan mode for BDD scenarios.
#[derive(Clone, Copy, Debug, Default)]
enum BddScanMode {
    /// Emit one numeric row per scanned file carrying its byte length (or `rows_per_file` rows).
    #[default]
    EmitRows,
    /// Report `RuleAnswer::SyntaxRejected` on `a.txt` and a partial unknown on other files.
    SyntaxRejectedAndPartial,
}

/// Cucumber world shared across `query` and `rows` acceptance steps.
#[derive(Debug, Default, cucumber::World)]
struct Behavior {
    /// Input requests for `query` scenarios.
    query_requests: Vec<QueryRequest>,
    /// Observed results from the last `query` run.
    query_results: Vec<Result<QueryReport, QueryError>>,
    /// Cold-run emitted rows captured for exact warm-hit equality checks.
    cold_rows: Vec<ryo_query::EmittedRow>,
    /// Shared in-memory kept scopes surviving across reruns in a scenario.
    kept_scopes: Arc<Mutex<BTreeMap<KeptKey, KeptScope>>>,
    /// Optional cache lookup error injected for degraded-miss scenarios.
    lookup_error: Option<CacheError>,
    /// Whether the BDD scheduler should fail with `SchedulerError::NoWorkers`.
    fail_scheduler: bool,
    /// Optional spanned refusal returned by `RefusalOutboundPort`.
    spanned_refusal: Option<Refusal>,
    /// Scan mode active for `query` scenarios.
    scan_mode: BddScanMode,
    /// Load calls recorded on the most recent `query` run.
    last_load_calls: usize,
    /// Scan calls recorded on the most recent `query` run.
    last_scan_calls: usize,
    /// File paths provisioned in the `rows` corpus.
    rows_files: Vec<String>,
    /// Rows emitted per file in `rows` scenarios.
    rows_per_file: usize,
    /// Budget answer for `rows` scenarios.
    rows_budget: Option<Result<MemoryBytes, MemoryError>>,
    /// Resident-bytes answer for `rows` scenarios.
    rows_resident: Option<Result<MemoryBytes, MemoryError>>,
    /// Queries passed to `rows`.
    rows_queries: Vec<RyoQlQuery>,
    /// Headings answers scripted per query in `rows`.
    rows_headings: Vec<Result<Vec<Heading>, QueryHeadingsError>>,
    /// Display row limit for `rows`.
    rows_limit: RowLimit,
    /// Captured `rows` verdict.
    rows_result: Option<Result<RunReport, RowsError>>,
    /// Observed `MemoryOutboundPort::budget` calls during `rows`.
    rows_memory_budget_calls: usize,
}

#[path = "support/tables/fake.rs"]
mod fake_store;

use fake_store::{Store as BddStore, TestTable as BddAnswers};

/// Worker scratch for `BddScan`.
#[derive(Debug)]
struct BddScratch;

impl WorkerState for BddScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Scan test double for BDD scenarios.
#[derive(Clone, Debug)]
struct BddScan<D> {
    /// Match the dictionary type of the paired cross-file worker.
    dictionaries: core::marker::PhantomData<fn() -> D>,
    /// Scan call counter.
    scans: Arc<AtomicUsize>,
    /// Active scan mode.
    mode: BddScanMode,
    /// Rows emitted per file in `EmitRows` mode.
    rows_per_file: usize,
}

/// Relation projector shared by scan and cross-file workers.
type FixtureProjector<I> =
    ryo_relations::FormService<ryo_relations::RowEncoder<I>, ryo_relations::RowWriterService<I>, I>;

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>> ScanWorkers
    for BddScan<D>
{
    type Instruments = Recorder;
    type Store = BddStore;
    type Host = RequestHosts;
    type Project =
        ProjectPopulation<BddStore, Recorder, SymbolTableService, FixtureProjector<Recorder>, D>;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = BddScratch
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
        BddScratch
    }
}

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>> ScanServicePort
    for BddScan<D>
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
        let _prev = self.scans.fetch_add(1_usize, Ordering::SeqCst);
        let byte_len = match file.read {
            FileRead::Available { bytes, .. } => {
                let slice: &[u8] = bytes.into();
                u64::try_from(slice.len()).unwrap_or(u64::MAX)
            }
            FileRead::Missing(_) | FileRead::Unreadable(_) => 0_u64,
        };
        for enabled in file.rules.rules {
            let answer = match self.mode {
                BddScanMode::EmitRows => {
                    let mut rows = Vec::with_capacity(self.rows_per_file);
                    for idx in 0_usize..self.rows_per_file {
                        let val = byte_len.saturating_add(u64::try_from(idx).unwrap_or(0_u64));
                        let line = u32::try_from(idx.saturating_add(1_usize)).unwrap_or(1_u32);
                        rows.push((vec![CellWord::from(val)], line, 1_u32));
                    }
                    RuleAnswer::Rows {
                        rows: BddAnswers {
                            kinds: vec![CellKind::Number],
                            rows,
                            index: Vec::new(),
                        },
                        words: AnswerWords::new(),
                        partial: Vec::new(),
                    }
                }
                BddScanMode::SyntaxRejectedAndPartial => {
                    if <&str>::from(file.path) == "a.txt" {
                        RuleAnswer::SyntaxRejected
                    } else {
                        RuleAnswer::Rows {
                            rows: BddAnswers {
                                kinds: vec![CellKind::Number],
                                rows: vec![(vec![CellWord::from(byte_len)], 1_u32, 1_u32)],
                                index: Vec::new(),
                            },
                            words: AnswerWords::new(),
                            partial: vec![PartialRead {
                                relation: PartialRelation::Catalog(Relation::FilesystemLineCount),
                                cause: PartialCause::from("incomplete facts".to_owned()),
                                lacking: Missing::Any,
                            }],
                        }
                    }
                }
            };
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer,
            });
        }
        ScanResult {
            counters: ScanCounters::default(),
            status: Ok(()),
        }
    }
}

/// Minimal missing-contribution adapter for BDD.
#[derive(Clone, Debug, Default)]
struct BddMissing;

impl MissingContribution for BddMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

/// Cross-file test double for BDD scenarios.
struct BddCrossFile<Backend>(Backend);

/// Worker types for the real population and handover services.
struct BddCrossFileEnv<Prefix, B, Trees, D>(std::marker::PhantomData<(Prefix, B, Trees, D)>);
impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
> CrossFileEnv for BddCrossFileEnv<Prefix, B, Trees, D>
{
    type Dictionaries = D;
    type Trees = Trees;
    type Language = BddLanguage;
    type Stores = BddStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Recorder>;
    type Symbols = SymbolTableService;
    type Projector = FixtureProjector<Recorder>;
    type Run = RunService<
        KernelsService<CompareService<Recorder>, Recorder, D>,
        StopsService<Recorder, Prefix>,
        Recorder,
    >;
    type Locate = Trees::Locate;
    type Spread = SerialSpread<Recorder>;
    type Budget = B;
    type Missing = BddMissing;
    type Instruments = Recorder;
}
/// Bind the population and handover worker to the selected tree lookup.
fn bdd_cross_file<B, Trees, D>(
    budget: B,
    rec: Recorder,
    dictionaries: D,
    trees: Trees,
) -> BddCrossFile<
    impl CrossFileServicePort<
        Instruments = Recorder,
        Stores = BddStore,
        Store = BddStore,
        Dictionaries = D,
        Host = RequestHosts,
        Symbols = SymbolTableService,
        Projector = FixtureProjector<Recorder>,
    >,
>
where
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
{
    let run = RunService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), rec.clone()),
            CompareService::new(ryo_operators::FunctionItems::all(), rec.clone()),
            dictionaries.clone(),
            rec.clone(),
        ),
        StopsService::new(
            ryo_operators::FunctionItems::all(),
            ryo_operators::factory::new(rec.clone(), trees.lookup().clone()).prefix(),
            rec.clone(),
        ),
        rec.clone(),
    );
    BddCrossFile(
        ryo_engine::factory::new({
            let sources = ryo_engine::ProjectSourceParts {
                language: Arc::new(BddLanguage),
                stores: Arc::new(BddStore),
                catalog: Arc::new(CatalogService),
                symbols: Arc::new(SymbolTableService),
                dictionaries,
                instruments: rec,
            };
            let population = ryo_engine::factory::new(ryo_engine::PopulationParts {
                sources: sources.clone(),
                description: DescriptionService,
                projector: ryo_relations::FormService::new(
                    ryo_relations::RowEncoder::new(sources.instruments.clone()),
                    ryo_relations::RowWriterService::new(sources.instruments.clone()),
                    sources.instruments.clone(),
                ),
            })
            .population();
            CrossFileParts::<BddCrossFileEnv<_, _, _, _>, _> {
                population,
                operators: OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    sources.instruments.clone(),
                ),
                run,
                locate: trees.locate(),
                spread: SerialSpread::new(sources.instruments.clone()),
                budget,
                missing: BddMissing,
                trees,
                sources,
            }
        })
        .cross_file(),
    )
}

impl<D, Backend> CrossFileServicePort for BddCrossFile<Backend>
where
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
    Backend: CrossFileServicePort<
            Instruments = Recorder,
            Stores = BddStore,
            Store = BddStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<Recorder>,
        >,
{
    type Stores = BddStore;
    type Dictionaries = D;
    type Store = BddStore;
    type Host = RequestHosts;
    type Instruments = Recorder;
    type Symbols = SymbolTableService;
    type Projector = FixtureProjector<Self::Instruments>;

    fn project_population<O>(
        &self,
        _programs: &ryo_programs::Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> ProjectPopulation<
        BddStore,
        Recorder,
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
        _retained: &mut ClosedPopulations<BddAnswers>,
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

/// Empty language port for BDD scenarios.
#[derive(Clone, Debug, Default)]
struct BddLanguage;

impl LanguagePort for BddLanguage {
    type Instruments = Recorder;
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

/// Lowering environment for BDD program preparation.
struct BddLoadEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Recorder>,
    /// Recorder for merge and normalization.
    instruments: Recorder,
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for BddLoadEnv {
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

/// Self-contained `LoadOutboundPort` counting every load envelope call.
#[derive(Clone, Debug)]
struct BddLoad {
    /// Envelope call counter.
    calls: Arc<AtomicUsize>,
}

/// Builds one admitted entry for BDD program preparation.
fn bdd_admitted_entry(rule: RuleOrdinal, plan: ryo_operators::PreparedProgram) -> LoadEntry {
    LoadEntry {
        rule,
        result: Ok(AdmittedRule {
            plan,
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
    }
}

/// Loads one BDD rule group into [`LoadedRules`].
fn bdd_load_group(
    group: &ryo_query::outbound::load::types::LoadGroup<'_>,
    lower: &impl ryo_plan::lower::interface::LowerServicePort,
    prepare: &impl ryo_operators::Prepare,
) -> LoadedRules {
    let dictionary_service = ryo_symbols::factory::new(instrumentation::Off);
    let mut dictionary = dictionary_service.layer(&FrozenDictionary::default());
    let _empty = dictionary_service.intern(&mut dictionary, TextBytes::from(&[][..]));
    let absent = dictionary_service.reserve(&mut dictionary, TextBytes::from(&[][..]));
    let mut planned_rules = Vec::new();
    let mut entries = Vec::new();
    let mut refused = Vec::new();

    for pack in group.packs {
        for rule in pack.rules {
            let is_broken = match rule.text {
                RuleText::Written(text) => format!("{text:?}").contains("???"),
                RuleText::Missing => true,
            };
            if is_broken {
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

    for planned in &plan.rules {
        let worker = [WorkerRule {
            rule: planned.rule,
            given: Vec::new(),
            binding: BindingNumber(Count::from(0_usize)),
            slice: BindingSlice::Ordinary,
        }];
        let prepared = lower.logical(&plan, &worker, |logical, _| {
            prepare.prepare(logical, &[], &mut dictionary)
        });
        assert!(prepared.is_ok(), "bdd program must prepare");
        if let Ok(program) = prepared {
            entries.push(bdd_admitted_entry(planned.rule, program));
        }
    }

    let frozen = dictionary_service.freeze(dictionary);
    LoadedRules {
        programs: programs(frozen, absent, vec![plan], entries),
        refused,
    }
}

impl LoadOutboundPort for BddLoad {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let rec = Recorder::default();
        let lower = ryo_plan::factory::new(LowerParts {
            sessions: BddLoadEnv {
                catalog: CatalogService,
                operators: OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    rec.clone(),
                ),
                instruments: rec.clone(),
            },
            expand: {
                let arguments = ArgumentsService::new(rec.clone());
                let parsers = ParsersService::new(arguments.clone(), rec.clone());
                let text = TextOpsService::new(arguments.clone(), parsers.clone(), rec.clone());
                let calls = OperatorsService::new(arguments.clone(), parsers, text, rec.clone());
                ryo_plan::ExpansionService::new(
                    CatalogService,
                    OperatorCatalogService::new(ryo_operators::OperatorItems::all(), rec.clone()),
                    arguments,
                    calls,
                    rec.clone(),
                )
            },
            kind_check: ryo_plan::KindCheckService::new(
                CatalogService,
                CompareService::new(ryo_operators::FunctionItems::all(), rec.clone()),
                rec.clone(),
            ),
            typing: ryo_plan::factory::new((
                ryo_relations::factory::new(rec.clone()),
                ryo_plan::factory::new(rec.clone()).sessions(),
            ))
            .typing(),
            passes: PassesService::new(rec.clone()),
            partition: ryo_plan::factory::new(rec.clone()).partition(),
            instruments: rec.clone(),
        })
        .lower();
        let prepare = PrepareService::new(
            KernelsService::new(
                &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), rec.clone()),
                CompareService::new(ryo_operators::FunctionItems::all(), rec.clone()),
                ryo_symbols::factory::new(rec.clone()),
                rec.clone(),
            ),
            ryo_symbols::factory::new(rec.clone()),
            rec,
        );

        groups
            .groups
            .iter()
            .map(|group| bdd_load_group(group, &lower, &prepare))
            .collect()
    }
}

/// In-memory `CorpusOutboundPort` for BDD scenarios.
#[derive(Clone, Debug, Default)]
struct BddCorpus {
    /// Stored files keyed by path.
    files: BTreeMap<FilePath, CorpusFile>,
}

/// Builds a `Given` stamp for one in-memory `CorpusFile`.
fn given_stamp(file: &CorpusFile) -> Stamp {
    Stamp {
        origin: FileOrigin::Given,
        size: FileSize::from(u64::try_from(file.bytes.as_ref().len()).unwrap_or(u64::MAX)),
        executable: file.executable,
    }
}

impl CorpusOutboundPort for BddCorpus {
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        match listing {
            CorpusListing::Listed(paths) => Ok(CorpusInventory::Listed {
                paths,
                overlay: Vec::new(),
            }),
            CorpusListing::Walked => Ok(CorpusInventory::Walked(
                self.files
                    .values()
                    .map(|file| {
                        CorpusInput::Available(OwnedCorpusEntry::Stamped(StampedEntry {
                            path: file.path.clone(),
                            stamp: given_stamp(file),
                        }))
                    })
                    .collect(),
            )),
        }
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let path = match entry {
            CorpusEntry::Listed(path) => path,
            CorpusEntry::Stamped(stamped) => &stamped.path,
        };
        let Some(file) = self.files.get(path) else {
            return Err(CorpusError::Missing {
                path: path.clone(),
                reason: ReadFailure::from("not found".to_owned()),
            });
        };
        Ok(FileVersion {
            bytes: file.bytes.clone(),
            stamp: given_stamp(file),
        })
    }

    fn root(&self) -> RootState {
        RootState::Usable
    }

    fn missing_contribution(&self, _root: &OriginatingRoot, _path: &FilePath) -> ReadFailure {
        ReadFailure::from("missing".to_owned())
    }

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        let Some(file) = self.files.get(path) else {
            return Ok(FileStat::Missing);
        };
        Ok(FileStat::Found(StampedEntry {
            path: path.clone(),
            stamp: given_stamp(file),
        }))
    }

    fn executable(&self, path: &FilePath) -> Result<ExecutablePermission, ReadFailure> {
        self.files
            .get(path)
            .map(|file| file.executable)
            .ok_or_else(|| ReadFailure::from("not found".to_owned()))
    }

    fn observe_entry(&self, path: &Path) -> ObservedEntryState {
        let Some(raw) = path.to_str() else {
            return ObservedEntryState::Unknown;
        };
        if self.files.contains_key(&FilePath::from(raw.to_owned())) {
            ObservedEntryState::File
        } else {
            ObservedEntryState::Missing
        }
    }

    fn observed(&self, _visit: impl FnMut(&Path, ObservedEntryState)) {}
}

/// Simple `PathGlobsOutboundPort` accepting all paths when filters are empty.
#[derive(Clone, Copy, Debug, Default)]
struct BddGlobs;

impl PathGlobsOutboundPort for BddGlobs {
    type Compiled = Vec<String>;

    fn compile(&self, globs: &[Glob]) -> Result<Self::Compiled, PathGlobsError> {
        Ok(globs.iter().map(|glob| glob.as_ref().to_owned()).collect())
    }

    fn parse(&self, _glob: &Glob) -> Result<(), PathGlobsError> {
        Ok(())
    }

    fn select(
        &self,
        paths: &ryo_query::outbound::path_globs::types::SortedPaths,
        includes: &[&Self::Compiled],
        exclude: &Self::Compiled,
        out: &mut Vec<GlobPathOrdinal>,
    ) {
        out.clear();
        for (idx, path) in paths.as_ref().iter().enumerate() {
            let text = path.as_ref();
            let matched_inc = includes
                .iter()
                .all(|set| set.is_empty() || set.iter().any(|pat| pat == text || pat == "**/*"));
            let excluded = exclude.iter().any(|pat| pat == text);
            if matched_inc && !excluded {
                out.push(GlobPathOrdinal::from(
                    u32::try_from(idx).unwrap_or(u32::MAX),
                ));
            }
        }
    }
}

/// In-memory `CacheOutboundPort` for BDD scenarios.
#[derive(Clone, Debug)]
struct BddCache {
    /// Shared kept scopes map.
    scopes: Arc<Mutex<BTreeMap<KeptKey, KeptScope>>>,
    /// Optional read error.
    lookup_error: Option<CacheError>,
}

impl CacheOutboundPort for BddCache {
    fn persistence(&self) -> ryo_query::outbound::cache::types::CachePersistence {
        ryo_query::outbound::cache::types::CachePersistence::Active
    }

    fn read(&self) -> Result<Kept, CacheError> {
        if let Some(err) = &self.lookup_error {
            return Err(err.clone());
        }
        let scopes = self
            .scopes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|(&key, scope)| KeptEntry {
                key,
                scope: scope.clone(),
            })
            .collect();
        Ok(Kept { scopes })
    }

    fn keep(&self, updates: &Kept) -> Result<(), CacheError> {
        let mut guard = self.scopes.lock().unwrap_or_else(PoisonError::into_inner);
        for entry in &updates.scopes {
            let _prev = guard.insert(entry.key, entry.scope.clone());
        }
        Ok(())
    }
}

/// Discard `SessionReportOutboundPort` for BDD.
#[derive(Clone, Copy, Debug, Default)]
struct BddSessionReport;

impl SessionReportOutboundPort for BddSessionReport {
    fn round(&self, _tally: &RoundTally) {}
}

/// Scripted `RefusalOutboundPort` for BDD.
#[derive(Clone, Debug)]
struct BddRefusal {
    /// Scripted answer (`Unspanned` when `None`).
    answer: Option<Refusal>,
}

impl RefusalOutboundPort for BddRefusal {
    fn refusal(&self, _query: &RyoQlQuery, _hosted: &[HostedRelation]) -> Refusal {
        self.answer.clone().unwrap_or(Refusal::Unspanned)
    }
}

/// Inline sequential `SchedulerOutboundPort` for BDD.
#[derive(Clone, Copy, Debug, Default)]
struct BddScheduler {
    /// Whether `spread` should fail with `SchedulerError::NoWorkers`.
    fail: bool,
}

impl SchedulerOutboundPort for BddScheduler {
    fn spread<J, T, F>(&self, jobs: Vec<J>, work: F) -> Result<Spread<T>, SchedulerError>
    where
        J: Send,
        T: Send,
        F: Fn(JobNumber, J) -> T + Sync,
    {
        if self.fail {
            return Err(SchedulerError::NoWorkers);
        }
        let mut values = Vec::with_capacity(jobs.len());
        for (idx, job) in jobs.into_iter().enumerate() {
            values.push(work(
                JobNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                job,
            ));
        }
        Ok(Spread { values })
    }

    fn on_owner<T, F>(&self, work: F) -> Result<T, SchedulerError>
    where
        T: Send,
        F: FnOnce() -> T + Send,
    {
        Ok(work())
    }

    fn spread_workers<T, F>(
        &self,
        limit: ryo_query::JobCount,
        work: F,
    ) -> Result<Spread<T>, SchedulerError>
    where
        T: Send,
        F: Fn(JobNumber, ryo_query::JobCount) -> T + Sync,
    {
        let active = u32::from(limit).min(1_u32);
        let share = ryo_query::JobCount::from(active);
        let slots = vec![share; usize::try_from(active).unwrap_or(0_usize)];
        self.spread(slots, work)
    }
}

/// Scripted `MemoryOutboundPort` for BDD `rows` scenarios.
#[derive(Clone, Debug)]
struct BddMemory {
    /// Scripted budget answer.
    budget: Result<MemoryBytes, MemoryError>,
    /// Scripted resident-bytes answer.
    resident: Result<MemoryBytes, MemoryError>,
    /// Count of `budget()` calls.
    budget_calls: Arc<AtomicUsize>,
}

impl MemoryOutboundPort for BddMemory {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        let _prev = self.budget_calls.fetch_add(1_usize, Ordering::SeqCst);
        self.budget.clone()
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        self.resident.clone()
    }
}

/// Shared synchronized queue of scripted heading results.
type HeadingQueue = Arc<Mutex<VecDeque<Result<Vec<Heading>, QueryHeadingsError>>>>;

/// Scripted `QueryHeadingsOutboundPort` for BDD `rows` scenarios.
#[derive(Clone, Debug)]
struct BddHeadings {
    /// Queued answers popped in query order.
    answers: HeadingQueue,
}

impl QueryHeadingsOutboundPort for BddHeadings {
    fn headings(&self, _query: &RyoQlQuery) -> Result<Vec<Heading>, QueryHeadingsError> {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| Ok(Vec::new()))
    }
}

/// BDD environment for `QueryUseCase`.
struct BddQueryEnv<Coordinator, D>(core::marker::PhantomData<(Coordinator, D)>);

impl<
    Coordinator: CrossFileServicePort<
            Instruments = Recorder,
            Stores = BddStore,
            Store = BddStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<Recorder>,
        >,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
> PipelineEnv for BddQueryEnv<Coordinator, D>
{
    type CrossFile = Coordinator;
    type Scan = BddScan<D>;
    type Language = BddLanguage;
    type Load = BddLoad;
    type Corpus = BddCorpus;
    type PathGlobs = BddGlobs;
    type Cache = BddCache;
    type SessionReport = BddSessionReport;
    type Refusal = BddRefusal;
    type Scheduler = BddScheduler;
    type Instruments = Recorder;
}

/// BDD environment for `RowsUseCase`.
struct BddRowsEnv<Coordinator, D>(core::marker::PhantomData<(Coordinator, D)>);

impl<
    Coordinator: CrossFileServicePort<
            Instruments = Recorder,
            Stores = BddStore,
            Store = BddStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<Recorder>,
        >,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
> RowsEnv for BddRowsEnv<Coordinator, D>
{
    type CrossFile = Coordinator;
    type Scan = BddScan<D>;
    type Language = BddLanguage;
    type Load = BddLoad;
    type Corpus = BddCorpus;
    type PathGlobs = BddGlobs;
    type Cache = BddCache;
    type SessionReport = BddSessionReport;
    type Refusal = BddRefusal;
    type Scheduler = BddScheduler;
    type Memory = BddMemory;
    type Headings = BddHeadings;
    type Instruments = Recorder;
}

/// Builds a valid minimal RyoQL query projecting `lines`.
fn line_count_query() -> Option<RyoQlQuery> {
    RyoQlQuery::try_from(QueryView::from(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    ))
    .ok()
}

/// Builds a syntactically broken RyoQL query.
fn broken_query() -> Option<RyoQlQuery> {
    RyoQlQuery::try_from(QueryView::from("let broken = ???;")).ok()
}

/// Builds a single-entry rule map from `name` and an optional parsed query.
fn single_rule_map(name: &str, query: Option<RyoQlQuery>) -> BTreeMap<RuleId, NamedQuery> {
    let mut rules = BTreeMap::new();
    if let (Ok(id), Some(inner)) = (RuleId::try_from(WrittenText::from(name.to_owned())), query) {
        let _prev = rules.insert(
            id,
            NamedQuery {
                observations: Vec::new(),
                query: inner,
                applicability: QueryApplicability::Always,
                parameters: BTreeMap::new(),
                include: Vec::new(),
                exclude: Vec::new(),
            },
        );
    }
    rules
}

/// Builds a [`QueryRequest`] over in-memory given sources.
fn given_request(rules: BTreeMap<RuleId, NamedQuery>, sources: Vec<(&str, &str)>) -> QueryRequest {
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
        corpus: Corpus::Given(
            sources
                .into_iter()
                .map(|(path, text)| CaseSource {
                    path: FilePath::from(path.to_owned()),
                    text: SourceText::from(text),
                    executable: ExecutablePermission::PosixNotExecutable,
                })
                .collect(),
        ),
        beside: Vec::new(),
    }
}

/// Executes `world.query_requests` through a fresh `QueryUseCase` sharing `world.kept_scopes`.
fn bdd_query_run(world: &mut Behavior) {
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let loads = Arc::new(AtomicUsize::new(0_usize));
    let kit = Recorder::default();
    let uc = ryo_query::factory::new(PipelineParts::<BddQueryEnv<_, _>> {
        scan: BddScan {
            dictionaries: core::marker::PhantomData,
            scans: Arc::clone(&scans),
            mode: world.scan_mode,
            rows_per_file: 1_usize,
        },
        cross_file: bdd_cross_file(
            ryo_engine::factory::new(kit.clone()).budget(),
            kit.clone(),
            ryo_symbols::factory::new(kit.clone()),
            ryo_language::testing::trees::factory::new(kit.clone()),
        ),
        language: BddLanguage,
        load: BddLoad {
            calls: Arc::clone(&loads),
        },
        corpus: BddCorpus::default(),
        path_globs: BddGlobs,
        cache: BddCache {
            scopes: Arc::clone(&world.kept_scopes),
            lookup_error: world.lookup_error.clone(),
        },
        session_report: BddSessionReport,
        refusal: BddRefusal {
            answer: world.spanned_refusal.clone(),
        },
        scheduler: BddScheduler {
            fail: world.fail_scheduler,
        },
        instruments: kit,
    })
    .bind_findings();
    world.query_results = uc.query(world.query_requests.clone());
    world.last_load_calls = loads.load(Ordering::SeqCst);
    world.last_scan_calls = scans.load(Ordering::SeqCst);
}

/// Executes `world.rows_queries` through a `RowsUseCase`.
fn bdd_rows_run(world: &mut Behavior) {
    let budget_calls = Arc::new(AtomicUsize::new(0_usize));
    let files = world
        .rows_files
        .iter()
        .map(|path| {
            let fp = FilePath::from(path.clone());
            (
                fp.clone(),
                CorpusFile {
                    executable: ExecutablePermission::PosixNotExecutable,
                    path: fp,
                    bytes: OwnedFileBytes::from(b"data".as_slice()),
                },
            )
        })
        .collect();
    let kit = Recorder::default();
    let uc = ryo_query::factory::new((
        RowsPorts::<BddRowsEnv<_, _>> {
            scan: BddScan {
                dictionaries: core::marker::PhantomData,
                scans: Arc::new(AtomicUsize::new(0_usize)),
                mode: BddScanMode::EmitRows,
                rows_per_file: world.rows_per_file,
            },
            cross_file: bdd_cross_file(
                ryo_engine::factory::new(kit.clone()).budget(),
                kit.clone(),
                ryo_symbols::factory::new(kit.clone()),
                ryo_language::testing::trees::factory::new(kit.clone()),
            ),
            language: BddLanguage,
            load: BddLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
            },
            corpus: BddCorpus { files },
            path_globs: BddGlobs,
            cache: BddCache {
                scopes: Arc::default(),
                lookup_error: None,
            },
            session_report: BddSessionReport,
            refusal: BddRefusal { answer: None },
            scheduler: BddScheduler { fail: false },
            memory: BddMemory {
                budget: world
                    .rows_budget
                    .clone()
                    .unwrap_or_else(|| Ok(MemoryBytes::from(1000_u64))),
                resident: world
                    .rows_resident
                    .clone()
                    .unwrap_or_else(|| Ok(MemoryBytes::from(100_u64))),
                budget_calls: Arc::clone(&budget_calls),
            },
            headings: BddHeadings {
                answers: Arc::new(Mutex::new(world.rows_headings.clone().into())),
            },
        },
        kit,
    ))
    .bind_rows();
    world.rows_result = Some(uc.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: world.rows_queries.clone(),
        limit: world.rows_limit,
    }));
    world.rows_memory_budget_calls = budget_calls.load(Ordering::SeqCst);
}

/// The colocated acceptance features of this crate, sorted.
fn features()
-> ::std::result::Result<::std::vec::Vec<::std::path::PathBuf>, ::cargo_metadata::Error> {
    let tests = ::cargo_metadata::MetadataCommand::new()
        .manifest_path(::std::concat!(
            ::std::env!("CARGO_MANIFEST_DIR"),
            "/Cargo.toml"
        ))
        .no_deps()
        .other_options(::std::vec!["--offline".into(), "--locked".into()])
        .exec()?
        .workspace_root
        .join(::std::file!())
        .with_file_name("");
    let inbound = tests.with_file_name("src").join("inbound");
    let mut features = ::std::vec::Vec::new();
    for namespace in ["use_cases", "contracts"] {
        let owners = inbound.join(namespace);
        if !owners.is_dir() {
            continue;
        }
        for owner in ::std::fs::read_dir(owners)? {
            let owner = owner?.path();
            if owner.is_dir() {
                features.push(owner.join("acceptance.feature"));
            }
        }
    }
    features.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension == "feature")
    });
    features.sort();
    Ok(features)
}

/// Fails unless every feature parses, every scenario and outline carries exactly one case word,
/// and the features state a success and a refusal.
fn check(features: &[::std::path::PathBuf]) -> ::std::vec::Vec<usize> {
    ::std::assert!(!features.is_empty(), "no acceptance features discovered");
    let parsed = features
        .iter()
        .map(|feature| {
            ::cucumber::gherkin::Feature::parse_path(
                feature,
                ::cucumber::gherkin::GherkinEnv::default(),
            )
            .map_err(::std::boxed::Box::new)
        })
        .collect::<::std::result::Result<::std::vec::Vec<_>, _>>();
    ::std::assert!(parsed.is_ok(), "every feature parses");
    let scenarios = parsed
        .iter()
        .flatten()
        .flat_map(|feature| {
            feature
                .scenarios
                .iter()
                .chain(feature.rules.iter().flat_map(|rule| rule.scenarios.iter()))
        })
        .collect::<::std::vec::Vec<_>>();
    ::std::assert!(
        scenarios.iter().all(|scenario| !scenario.steps.is_empty()),
        "every scenario has executable steps"
    );
    ::std::assert!(
        scenarios.iter().all(|scenario| {
            (!matches!(
                scenario.keyword.as_str(),
                "Scenario Outline" | "Scenario Template"
            ) || !scenario.examples.is_empty())
                && scenario.examples.iter().all(|examples| {
                    examples
                        .table
                        .as_ref()
                        .is_some_and(|table| table.rows.len() > 1)
                })
        }),
        "every outline and Examples table has a data row"
    );
    let words = ["succeeds", "refuses", "fails", "rejects"];
    let one_word_each = scenarios.iter().all(|scenario| {
        scenario
            .tags
            .iter()
            .filter(|tag| words.contains(&tag.as_str()))
            .count()
            == 1
    });
    ::std::assert!(
        one_word_each,
        "every scenario and outline carries exactly one of @succeeds, @refuses, @fails, @rejects"
    );
    for word in ["succeeds", "refuses"] {
        let stated = scenarios
            .iter()
            .any(|scenario| scenario.tags.iter().any(|tag| tag == word));
        ::std::assert!(stated, "the features have a @{word} scenario");
    }
    parsed
        .iter()
        .flatten()
        .map(|feature| {
            let expanded = ::cucumber::feature::Ext::expand_examples(feature.clone());
            ::std::assert!(expanded.is_ok(), "every outline expands");
            expanded
                .iter()
                .map(|feature| {
                    let background = feature
                        .background
                        .as_ref()
                        .map_or(0, |background| background.steps.len());
                    let direct: usize = feature
                        .scenarios
                        .iter()
                        .map(|scenario| scenario.steps.len() + background)
                        .sum();
                    let rules: usize = feature
                        .rules
                        .iter()
                        .map(|rule| {
                            let background = background
                                + rule
                                    .background
                                    .as_ref()
                                    .map_or(0, |background| background.steps.len());
                            rule.scenarios
                                .iter()
                                .map(|scenario| scenario.steps.len() + background)
                                .sum::<usize>()
                        })
                        .sum();
                    ::std::assert!(direct + rules > 0, "every feature has executable scenarios");
                    direct + rules
                })
                .sum()
        })
        .collect()
}

/// Runs one feature, failing on a skipped step, on a failed step and when no step passed.
async fn run(feature: ::std::path::PathBuf, expected_steps: usize) {
    let result = <Behavior as ::cucumber::World>::cucumber()
        .with_default_cli()
        .fail_on_skipped()
        .run(feature)
        .await;
    let failed = ::cucumber::writer::Stats::<Behavior>::execution_has_failed(&result);
    let some_passed = ::cucumber::writer::Stats::<Behavior>::passed_steps(&result) != 0;
    ::std::assert!(!failed, "a step failed or was skipped");
    ::std::assert!(some_passed, "no step passed");
    ::std::assert_eq!(
        ::cucumber::writer::Stats::<Behavior>::passed_steps(&result),
        expected_steps,
        "every discovered scenario and example must execute"
    );
}

#[::tokio::main(flavor = "current_thread")]
async fn main() -> ::std::result::Result<(), ::cargo_metadata::Error> {
    let features = features()?;
    let expected = check(&features);
    for (feature, expected_steps) in features.into_iter().zip(expected) {
        run(feature, expected_steps).await;
    }
    Ok(())
}
