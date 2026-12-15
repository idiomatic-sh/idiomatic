//! Behavioral proofs for `RowsUseCase` and all seven
//! [`super::errors::RowsError`] variants.

use super::errors::RowsError;
use super::interface::RowsUseCase as _;
use super::types::RunRequest;
use crate::application::pipeline::errors::PipelineError;
use crate::application::pipeline::types::Port;
use crate::domain::decode::types::{Cell, CellNumber, CellSymbol, QueryPlurality, RowLimit, Slot};
use crate::domain::route::concepts::engine_plan::service_test::{
    FullProjectPopulation, FullProjector,
};
use crate::domain::route::types::RequestHosts;
use crate::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use crate::inbound::use_cases::rows::types::RowsEnv;
use crate::inbound::use_cases::rows::types::RowsPorts;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::cache::interface::CacheOutboundPort as _;
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::types::{
    CorpusFile, FileExecutable, FileSize, OwnedFileBytes, ReadFailure,
};
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::LoadGroups;
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::{MemoryBytes, MemoryFailure};
use crate::outbound::path_globs::fixtures::fake::PathGlobsFake;
use crate::outbound::query_headings::errors::QueryHeadingsError;
use crate::outbound::query_headings::interface::QueryHeadingsOutboundPort;
use crate::outbound::query_headings::types::{Heading, Message};
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
use crate::outbound::scheduler::types::WorkerCount;
use crate::outbound::session_report::fixtures::fake::SessionReportFake;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_symbols::intern::interface::InternServicePort as _;

use instrumentation::recording::Recorder;
use ryo_engine::{
    AnswerWords, ClosedPopulations, CrossFileAnswers, CrossFileError, CrossFileRun,
    CrossFileServicePort, CrossFileSink, FileAnswers, Handover, Handovers, JobRules, OpenCounters,
    ProjectInputs, ProjectPopulation, RuleAnswer, RuleOutcome, ScanCounters, ScanFile, ScanInputs,
    ScanResult, ScanServicePort, ScanWorkers, WorkerState,
};
use ryo_language::FileTrees;
use ryo_language::{
    FilePath, FileProject, LanguageConnection, LanguageError, LanguagePort, LinkedNames,
    ManifestReading, ProjectAnswer, ProjectEntries, ProjectToRead, SymbolTableService,
    UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCall, OperatorCatalogService, Prepare as _,
    PrepareService, RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_operators::{
    prefix::interface::PrefixServicePort, worker::interface::WorkerServicePort as _,
};
use ryo_plan::lower::types::LowerParts;
use ryo_plan::passes::service::PassesService;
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
    LoadedRules, RuleCoverage, programs,
};
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::types::Relation,
    description::types::{KindVocabularies, RelationName},
};
use ryo_ryoql::{
    Attribution, ByteOffset, QuerySpan, QueryView, RefusalMessage, RefusedKind, RefusedQuery,
    RyoQlQuery,
};
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::{
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn},
    },
    tables::types::WorkerShare,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::domain::route::service_test::fake_store::{
    Store as RowsFakeStore, TestTable as RowsFakeAnswers,
};

/// Worker scratch handle for `RowsFakeScan`.
#[derive(Debug)]
struct RowsScratch;

impl WorkerState for RowsScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

/// Fake `Scan` emitting `rows_per_file` numeric rows per enabled rule on each scanned file.
#[derive(Clone, Debug)]
struct RowsFakeScan<D> {
    dictionaries: core::marker::PhantomData<fn() -> D>,
    /// Number of rows emitted per rule per file.
    rows_per_file: usize,
}

/// Relation projector shared by scan and cross-file workers.
type FixtureProjector<I> =
    ryo_relations::FormService<ryo_relations::RowEncoder<I>, ryo_relations::RowWriterService<I>, I>;

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>> ScanWorkers
    for RowsFakeScan<D>
{
    type Instruments = Recorder;
    type Store = RowsFakeStore;
    type Host = RequestHosts;
    type Project = ProjectPopulation<
        RowsFakeStore,
        Recorder,
        SymbolTableService,
        FixtureProjector<Recorder>,
        D,
    >;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = RowsScratch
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
        RowsScratch
    }
}

impl<D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>> ScanServicePort
    for RowsFakeScan<D>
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
        for enabled in file.rules.rules {
            let mut rows = Vec::with_capacity(self.rows_per_file);
            for idx in 0_usize..self.rows_per_file {
                let val = u64::try_from(idx.saturating_add(1_usize)).unwrap_or(u64::MAX);
                let line = u32::try_from(idx.saturating_add(1_usize)).unwrap_or(u32::MAX);
                rows.push((vec![CellWord::from(val)], line, 1_u32));
            }
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::Rows {
                    rows: RowsFakeAnswers::from_rows(vec![CellKind::Number], rows),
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

/// Minimal fake `CrossFileServicePort` for `rows` tests.
struct RowsFakeCrossFile<Backend>(Backend);

/// Minimal missing-contribution adapter.
#[derive(Clone, Debug, Default)]
struct RowsDummyMissing;

impl ryo_engine::MissingContribution for RowsDummyMissing {
    fn missing_contribution(
        &self,
        _root: &ryo_language::RootPath,
        _path: &FilePath,
    ) -> ryo_language::ToolMessage {
        ryo_language::ToolMessage::from("missing".to_owned())
    }
}

struct RowsFakeCrossFileEnv<Prefix, B, Trees, D>(std::marker::PhantomData<(Prefix, B, Trees, D)>);
impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
> ryo_engine::CrossFileEnv for RowsFakeCrossFileEnv<Prefix, B, Trees, D>
{
    type Trees = Trees;
    type Dictionaries = D;
    type Language = RowsFakeLanguage;
    type Stores = RowsFakeStore;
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
    type Spread = ryo_engine::SerialSpread<Recorder>;
    type Budget = B;
    type Missing = RowsDummyMissing;
    type Instruments = Recorder;
}

/// Bind the population and handover worker to the selected tree lookup.
fn rows_fake_cross_file<B, Trees, D>(
    budget: B,
    rec: Recorder,
    dictionaries: D,
    trees: Trees,
) -> RowsFakeCrossFile<
    impl CrossFileServicePort<
        Instruments = Recorder,
        Stores = RowsFakeStore,
        Store = RowsFakeStore,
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
    RowsFakeCrossFile(
        ryo_engine::factory::new({
            let sources = ryo_engine::ProjectSourceParts {
                language: Arc::new(RowsFakeLanguage),
                stores: Arc::new(RowsFakeStore),
                catalog: Arc::new(CatalogService),
                symbols: Arc::new(SymbolTableService),
                dictionaries,
                instruments: rec,
            };
            let population = ryo_engine::factory::new(ryo_engine::PopulationParts {
                sources: sources.clone(),
                description: DescriptionService,
                projector: ryo_relations::form::service::FormService::new(
                    ryo_relations::cells::service::RowEncoder::new(sources.instruments.clone()),
                    ryo_relations::row_writer::service::RowWriterService::new(
                        sources.instruments.clone(),
                    ),
                    sources.instruments.clone(),
                ),
            })
            .population();
            ryo_engine::CrossFileParts::<RowsFakeCrossFileEnv<_, _, _, _>, _> {
                population,
                operators: OperatorCatalogService::new(
                    ryo_operators::OperatorItems::all(),
                    sources.instruments.clone(),
                ),
                run: RunService::new(
                    KernelsService::new(
                        &OperatorCatalogService::new(
                            ryo_operators::OperatorItems::all(),
                            sources.instruments.clone(),
                        ),
                        CompareService::new(
                            ryo_operators::FunctionItems::all(),
                            sources.instruments.clone(),
                        ),
                        sources.dictionaries.clone(),
                        sources.instruments.clone(),
                    ),
                    StopsService::new(
                        ryo_operators::FunctionItems::all(),
                        ryo_operators::factory::new(
                            sources.instruments.clone(),
                            trees.lookup().clone(),
                        )
                        .prefix(),
                        sources.instruments.clone(),
                    ),
                    sources.instruments.clone(),
                ),
                locate: trees.locate(),
                spread: ryo_engine::SerialSpread::new(sources.instruments.clone()),
                budget,
                missing: RowsDummyMissing,
                trees,
                sources,
            }
        })
        .cross_file(),
    )
}

impl<D, Backend> CrossFileServicePort for RowsFakeCrossFile<Backend>
where
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
    Backend: CrossFileServicePort<
            Instruments = Recorder,
            Stores = RowsFakeStore,
            Store = RowsFakeStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<Recorder>,
        >,
{
    type Stores = RowsFakeStore;
    type Dictionaries = D;
    type Store = RowsFakeStore;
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
        RowsFakeStore,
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
            ryo_symbols::lookup::types::TextId::from(0_u32),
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
        _retained: &mut ClosedPopulations<RowsFakeAnswers>,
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

/// Empty language port for `rows` tests.
#[derive(Clone, Debug, Default)]
struct RowsFakeLanguage;

impl LanguagePort for RowsFakeLanguage {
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

/// Environment wiring `LowerService::logical` for rows test program preparation.
struct RowsLoadEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Recorder>,
    /// Recorder for merge and normalization.
    instruments: Recorder,
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for RowsLoadEnv {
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

fn build_rows_lower(
    rec: &Recorder,
    operators: &OperatorCatalogService<Recorder>,
    compare: &CompareService<Recorder>,
) -> impl ryo_plan::lower::interface::LowerServicePort + use<> {
    ryo_plan::factory::new(LowerParts {
        sessions: RowsLoadEnv {
            catalog: CatalogService,
            operators: operators.clone(),
            instruments: rec.clone(),
        },
        expand: {
            let arguments = ArgumentsService::new(rec.clone());
            let parsers = ParsersService::new(arguments.clone(), rec.clone());
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), rec.clone());
            let calls = OperatorsService::new(arguments.clone(), parsers, text, rec.clone());
            ryo_plan::ExpansionService::new(
                CatalogService,
                operators.clone(),
                arguments,
                calls,
                rec.clone(),
            )
        },
        kind_check: ryo_plan::KindCheckService::new(CatalogService, compare.clone(), rec.clone()),
        typing: ryo_plan::factory::new((
            ryo_relations::factory::new(rec.clone()),
            ryo_plan::factory::new(rec.clone()).sessions(),
        ))
        .typing(),
        passes: PassesService::new(rec.clone()),
        partition: ryo_plan::factory::new(rec.clone()).partition(),
        instruments: rec.clone(),
    })
    .lower()
}

/// Self-contained `LoadOutboundPort` for `rows` tests using public `ryo_programs::programs(...)`.
#[derive(Clone, Debug, Default)]
struct RowsKernelLoad;

impl LoadOutboundPort for RowsKernelLoad {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let rec = Recorder::default();
        let operators =
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), rec.clone());
        let compare = CompareService::new(ryo_operators::FunctionItems::all(), rec.clone());
        let lower = build_rows_lower(&rec, &operators, &compare);
        let dictionaries = ryo_symbols::factory::new(rec.clone());
        let prepare = PrepareService::new(
            KernelsService::new(&operators, compare, dictionaries.clone(), rec.clone()),
            dictionaries,
            rec,
        );

        let mut results = Vec::with_capacity(groups.groups.len());
        for group in groups.groups {
            let dictionary_service = ryo_symbols::factory::new(instrumentation::Off);
            let mut dictionary = dictionary_service.layer(&FrozenDictionary::default());
            let _empty = dictionary_service.intern(&mut dictionary, TextBytes::from(&b""[..]));
            let absent = dictionary_service.reserve(&mut dictionary, TextBytes::from(&b""[..]));
            let mut planned_rules = Vec::new();
            for pack in group.packs {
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
                        .expect("rows fixture program must prepare")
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
            results.push(LoadedRules {
                programs: programs(frozen, absent, vec![plan], entries),
                refused: Vec::new(),
            });
        }
        results
    }
}

/// Sequence-scripted `MemoryOutboundPort` supporting distinct before/after readings and call counting.
#[derive(Clone, Debug)]
struct SequenceMemory {
    /// Budget answer.
    budget: Result<MemoryBytes, MemoryError>,
    /// Queue of resident-bytes readings returned in order (last repeats if exhausted).
    readings: Arc<Mutex<VecDeque<Result<MemoryBytes, MemoryError>>>>,
    /// Total `budget()` calls observed.
    budget_calls: Arc<AtomicUsize>,
}

impl SequenceMemory {
    /// Builds a memory probe answering `budget` and scripted `readings`.
    fn new(
        budget: Result<MemoryBytes, MemoryError>,
        readings: Vec<Result<MemoryBytes, MemoryError>>,
    ) -> Self {
        Self {
            budget,
            readings: Arc::new(Mutex::new(readings.into())),
            budget_calls: Arc::new(AtomicUsize::new(0_usize)),
        }
    }
}

impl MemoryOutboundPort for SequenceMemory {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        let _prev = self.budget_calls.fetch_add(1_usize, Ordering::SeqCst);
        self.budget.clone()
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        let mut queue = self.readings.lock().unwrap_or_else(PoisonError::into_inner);
        if queue.len() > 1_usize {
            queue
                .pop_front()
                .unwrap_or_else(|| Ok(MemoryBytes::from(0_u64)))
        } else {
            queue
                .front()
                .cloned()
                .unwrap_or_else(|| Ok(MemoryBytes::from(0_u64)))
        }
    }
}

/// Shared synchronized queue of scripted heading answers.
type HeadingQueue = Arc<Mutex<VecDeque<Result<Vec<Heading>, QueryHeadingsError>>>>;

/// Scripted `QueryHeadingsOutboundPort` answering a queue of per-query results.
#[derive(Clone, Debug)]
struct SequenceHeadings {
    /// Per-query answers popped in order.
    answers: HeadingQueue,
}

impl SequenceHeadings {
    /// Builds a headings double with one answer per query in order.
    fn new(answers: Vec<Result<Vec<Heading>, QueryHeadingsError>>) -> Self {
        Self {
            answers: Arc::new(Mutex::new(answers.into())),
        }
    }
}

impl QueryHeadingsOutboundPort for SequenceHeadings {
    fn headings(&self, _query: &RyoQlQuery) -> Result<Vec<Heading>, QueryHeadingsError> {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or_else(|| Ok(Vec::new()))
    }
}

/// Static test environment for `RowsUseCase`.
struct TestRowsEnv<Coordinator, D>(core::marker::PhantomData<(Coordinator, D)>);

impl<
    Coordinator: CrossFileServicePort<
            Instruments = Recorder,
            Stores = RowsFakeStore,
            Store = RowsFakeStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<Recorder>,
        >,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
> RowsEnv for TestRowsEnv<Coordinator, D>
{
    type CrossFile = Coordinator;
    type Scan = RowsFakeScan<D>;
    type Language = RowsFakeLanguage;
    type Load = RowsKernelLoad;
    type Corpus = CorpusFake;
    type PathGlobs = PathGlobsFake;
    type Cache = CacheFake;
    type SessionReport = SessionReportFake;
    type Refusal = RefusalFake;
    type Scheduler = SchedulerFake;
    type Memory = SequenceMemory;
    type Headings = SequenceHeadings;
    type Instruments = Recorder;
}

/// Parses a valid minimal query projecting `lines`.
fn sample_query() -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    ))
    .expect("sample query must parse")
}

/// Builds a `RowsUseCase` over the supplied test doubles and an explicit cache double.
fn build_rows_with_cache(
    rows_per_file: usize,
    files: Vec<&str>,
    memory: SequenceMemory,
    headings: SequenceHeadings,
    cache: CacheFake,
    recorder: Recorder,
) -> impl super::interface::RowsUseCase {
    let corpus_files: Vec<CorpusFile> = files
        .into_iter()
        .map(|name| CorpusFile {
            executable: FileExecutable::PosixNotExecutable,
            path: FilePath::from(name.to_owned()),
            bytes: OwnedFileBytes::from(b"content".as_slice()),
        })
        .collect();
    crate::factory::new((
        RowsPorts::<TestRowsEnv<_, _>> {
            scan: RowsFakeScan {
                dictionaries: core::marker::PhantomData,
                rows_per_file,
            },
            cross_file: rows_fake_cross_file(
                ryo_engine::factory::new(recorder.clone()).budget(),
                recorder.clone(),
                ryo_symbols::factory::new(recorder.clone()),
                ryo_language::testing::trees::factory::new(recorder.clone()),
            ),
            language: RowsFakeLanguage,
            load: RowsKernelLoad,
            corpus: CorpusFake::from_files(corpus_files),
            path_globs: PathGlobsFake,
            cache,
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            memory,
            headings,
        },
        recorder,
    ))
    .bind_rows()
}

/// Builds a `RowsUseCase` over the supplied test doubles.
fn build_rows(
    rows_per_file: usize,
    files: Vec<&str>,
    memory: SequenceMemory,
    headings: SequenceHeadings,
) -> impl super::interface::RowsUseCase {
    build_rows_with_cache(
        rows_per_file,
        files,
        memory,
        headings,
        CacheFake::new(),
        Recorder::default(),
    )
}

#[test]
fn rows_projects_unioned_headings_truncates_at_limit_and_fills_missing_cells() {
    let memory = SequenceMemory::new(
        Ok(MemoryBytes::from(1000_u64)),
        vec![
            Ok(MemoryBytes::from(100_u64)),
            Ok(MemoryBytes::from(200_u64)),
        ],
    );
    let headings = SequenceHeadings::new(vec![
        Ok(vec![Heading::from("lines")]),
        Ok(vec![Heading::from("lines"), Heading::from("extra")]),
    ]);
    let uc = build_rows(2_usize, vec!["a.txt"], memory, headings);
    let report = uc
        .rows(RunRequest {
            root: PathBuf::from("/repo"),
            queries: vec![sample_query(), sample_query()],
            limit: RowLimit::from(2_usize),
        })
        .expect("rows must succeed");

    assert_eq!(
        report.columns,
        vec![
            Heading::from("rule"),
            Heading::from("lines"),
            Heading::from("extra"),
            Heading::from("line"),
            Heading::from("column"),
        ],
        "several queries prefix rule, union headings once in order, and append line/column"
    );
    assert_eq!(
        report.total,
        RowCount::from(4_usize),
        "total counts all 4 rows"
    );
    assert_eq!(
        report.shown,
        RowCount::from(2_usize),
        "shown respects RowLimit(2)"
    );
    assert_eq!(
        report.rows.first().and_then(|row| row.cells.get(2_usize)),
        Some(&Slot::Nothing),
        "missing extra column fills with Slot::Nothing"
    );
    assert_eq!(
        report.rows.first().and_then(|row| row.cells.get(1_usize)),
        Some(&Slot::Value(Cell::Number(CellNumber::from(1_i64)))),
        "present numeric cell is preserved"
    );
}

#[test]
fn rows_preserves_headings_for_zero_rows() {
    let memory = SequenceMemory::new(
        Ok(MemoryBytes::from(1000_u64)),
        vec![Ok(MemoryBytes::from(100_u64))],
    );
    let headings = SequenceHeadings::new(vec![Ok(vec![Heading::from("line_count")])]);
    let uc = build_rows(0_usize, Vec::new(), memory, headings);
    let report = uc
        .rows(RunRequest {
            root: PathBuf::from("/repo"),
            queries: vec![sample_query()],
            limit: RowLimit::default(),
        })
        .expect("zero-row run must succeed");

    assert_eq!(
        report.columns,
        vec![
            Heading::from("line_count"),
            Heading::from("line"),
            Heading::from("column"),
        ],
        "zero-row single query retains checked headings"
    );
    assert_eq!(report.total, RowCount::from(0_usize), "zero total rows");
    assert_eq!(report.shown, RowCount::from(0_usize), "zero shown rows");
}

#[test]
fn refused_second_query_is_numbered_from_one_before_memory_probe() {
    let memory = SequenceMemory::new(
        Ok(MemoryBytes::from(1000_u64)),
        vec![Ok(MemoryBytes::from(100_u64))],
    );
    let budget_calls = Arc::clone(&memory.budget_calls);
    let headings = SequenceHeadings::new(vec![
        Ok(vec![Heading::from("line_count")]),
        Err(QueryHeadingsError::Refused {
            reason: Message::from("bad column"),
        }),
    ]);
    let recorder = Recorder::default();
    let uc = build_rows_with_cache(
        1_usize,
        vec!["a.txt"],
        memory,
        headings,
        CacheFake::new(),
        recorder.clone(),
    );
    let result = uc.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: vec![sample_query(), sample_query()],
        limit: RowLimit::default(),
    });
    assert_eq!(
        result,
        Err(RowsError::Query {
            reason: Message::from("rule `2`: bad column"),
        }),
        "second refused query must be numbered from 1"
    );
    assert_eq!(
        budget_calls.load(Ordering::SeqCst),
        0_usize,
        "memory port must not be read when headings refuse a query"
    );
    let observation = recorder.snapshot().expect("complete rows observations");
    let points = &observation
        .threads
        .get(&std::thread::current().id())
        .expect("calling thread")
        .points;
    let request = points
        .get("query.rows.request")
        .expect("request preparation");
    assert_eq!(request.calls, 1_u64);
    assert_eq!(request.outcomes.get("Failed"), Some(&1_u64));
    assert!(!points.contains_key("query.rows.report"));
}

#[test]
fn budget_exceeded_before_and_after_run_returns_memory_budget_exceeded() {
    let over_before = SequenceMemory::new(
        Ok(MemoryBytes::from(500_u64)),
        vec![Ok(MemoryBytes::from(900_u64))],
    );
    let headings_before = SequenceHeadings::new(vec![Ok(vec![Heading::from("line_count")])]);
    let uc_before = build_rows(1_usize, vec!["a.txt"], over_before, headings_before);
    let err_before = uc_before.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: vec![sample_query()],
        limit: RowLimit::default(),
    });
    assert!(
        matches!(
            err_before,
            Err(RowsError::MemoryBudgetExceeded {
                used: MemoryBytes(900_u64),
                budget: MemoryBytes(500_u64),
                ..
            })
        ),
        "exceeding budget before run must fail with MemoryBudgetExceeded"
    );

    let cache = CacheFake::new();
    let over_after = SequenceMemory::new(
        Ok(MemoryBytes::from(500_u64)),
        vec![
            Ok(MemoryBytes::from(200_u64)),
            Ok(MemoryBytes::from(750_u64)),
        ],
    );
    let headings_after = SequenceHeadings::new(vec![Ok(vec![Heading::from("line_count")])]);
    let uc_after = build_rows_with_cache(
        1_usize,
        vec!["a.txt"],
        over_after,
        headings_after,
        cache.clone(),
        Recorder::default(),
    );
    let err_after = uc_after.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: vec![sample_query()],
        limit: RowLimit::default(),
    });
    assert!(
        matches!(
            err_after,
            Err(RowsError::MemoryBudgetExceeded {
                used: MemoryBytes(750_u64),
                budget: MemoryBytes(500_u64),
                ..
            })
        ),
        "exceeding budget after run must fail with MemoryBudgetExceeded"
    );
    let cached = cache.read().expect("cache read succeeds");
    assert!(
        cached.scopes.is_empty(),
        "post-run MemoryBudgetExceeded must suppress cache publication"
    );
}

#[test]
fn rows_with_twelve_queries_preserves_exact_input_order() {
    let query_count = 12_usize;
    let memory = SequenceMemory::new(
        Ok(MemoryBytes::from(1000_u64)),
        vec![
            Ok(MemoryBytes::from(100_u64)),
            Ok(MemoryBytes::from(150_u64)),
        ],
    );
    let headings = SequenceHeadings::new(
        std::iter::repeat_with(|| Ok(vec![Heading::from("lines")]))
            .take(query_count)
            .collect(),
    );
    let recorder = Recorder::default();
    let uc = build_rows_with_cache(
        1_usize,
        vec!["a.txt"],
        memory,
        headings,
        CacheFake::new(),
        recorder.clone(),
    );
    let report = uc
        .rows(RunRequest {
            root: PathBuf::from("/repo"),
            queries: vec![sample_query(); query_count],
            limit: RowLimit::from(11_usize),
        })
        .expect("12-query rows run must succeed");
    assert_eq!(report.total, RowCount::from(12_usize));
    assert_eq!(report.shown, RowCount::from(11_usize));
    let rule_labels: Vec<String> = report
        .rows
        .iter()
        .map(|row| match row.cells.first() {
            Some(Slot::Value(Cell::Symbol(CellSymbol(text)))) => text.to_string(),
            other => panic!("expected rule symbol cell, got {other:?}"),
        })
        .collect();
    let expected: Vec<String> = (1_usize..=11_usize)
        .map(|idx| format!("{idx:02}"))
        .collect();
    assert_eq!(
        rule_labels, expected,
        "10+ queries must stay in exact input order rather than lexicographic 1, 10, 11, 2"
    );
    let observation = recorder.snapshot().expect("complete rows observations");
    let points = &observation
        .threads
        .get(&std::thread::current().id())
        .expect("calling thread")
        .points;
    let request = points
        .get("query.rows.request")
        .expect("request preparation");
    assert_eq!(request.calls, 1_u64);
    assert_eq!(request.outcomes.get("Succeeded"), Some(&1_u64));
    assert_eq!(
        points
            .get("query.rows.report")
            .expect("completed report")
            .calls,
        1_u64
    );
}

#[test]
fn memory_probe_failure_maps_to_io_memory() {
    let failing_mem = SequenceMemory::new(
        Err(MemoryError::Unreadable {
            reason: MemoryFailure::from("mem fail".to_owned()),
        }),
        Vec::new(),
    );
    let headings = SequenceHeadings::new(vec![Ok(vec![Heading::from("line_count")])]);
    let uc = build_rows(1_usize, vec!["a.txt"], failing_mem, headings);
    let mem_err = uc.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: vec![sample_query()],
        limit: RowLimit::default(),
    });
    assert!(
        matches!(
            mem_err,
            Err(RowsError::Io {
                what: Port::Memory,
                ..
            })
        ),
        "memory failure must map to RowsError::Io(Port::Memory)"
    );
}

#[test]
fn pipeline_errors_map_to_all_seven_run_error_variants() {
    let id = RuleId::try_from(WrittenText::from("1".to_owned())).expect("rule id must be valid");
    let refused = RefusedQuery {
        kind: RefusedKind::Syntax,
        message: RefusalMessage::from("bad syntax".to_owned()),
        span: QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(3_usize),
        },
        origin: Attribution::Unlocated,
    };

    assert_eq!(
        RowsError::from_pipeline(
            PipelineError::Rule {
                id: id.clone(),
                error: refused,
            },
            QueryPlurality::One
        ),
        RowsError::Query {
            reason: Message::from("bad syntax"),
        },
        "single-query rule refusal omits rule prefix"
    );
    assert_eq!(
        RowsError::from_pipeline(
            PipelineError::MissingParameter { id: id.clone() },
            QueryPlurality::Several
        ),
        RowsError::Query {
            reason: Message::from("rule `1`: missing parameter"),
        },
        "multi-query missing parameter includes rule prefix"
    );
    assert_eq!(
        RowsError::from_pipeline(
            PipelineError::Execution {
                reason: Message::from("boom"),
            },
            QueryPlurality::One
        ),
        RowsError::Evaluate {
            reason: Message::from("boom"),
        },
        "execution maps to Evaluate"
    );
    assert_eq!(
        RowsError::from_pipeline(
            PipelineError::Io {
                what: Port::Corpus,
                reason: ReadFailure::from("denied".to_owned()),
            },
            QueryPlurality::One
        ),
        RowsError::Io {
            what: Port::Corpus,
            reason: ReadFailure::from("denied".to_owned()),
        },
        "Io stays Io"
    );
}

#[test]
fn pipeline_budget_size_path_and_language_errors_map_cleanly() {
    let id = RuleId::try_from(WrittenText::from("1".to_owned())).expect("rule id must be valid");
    assert_eq!(
        RowsError::from_pipeline(
            PipelineError::PathNotText {
                path: PathBuf::from("/bad"),
            },
            QueryPlurality::One
        ),
        RowsError::PathNotText {
            path: PathBuf::from("/bad"),
        },
        "PathNotText stays PathNotText"
    );
    assert_eq!(
        RowsError::from_pipeline(
            PipelineError::TooLarge {
                size: FileSize::from(10_u64),
                budget: FileSize::from(5_u64),
            },
            QueryPlurality::One
        ),
        RowsError::TooLarge {
            size: FileSize::from(10_u64),
            budget: FileSize::from(5_u64),
        },
        "TooLarge stays TooLarge"
    );
    assert_eq!(
        RowsError::from_pipeline(
            PipelineError::MemoryBudgetExceeded {
                used: MemoryBytes::from(9_u64),
                budget: MemoryBytes::from(4_u64),
                plans: vec![id.clone()],
            },
            QueryPlurality::One
        ),
        RowsError::MemoryBudgetExceeded {
            used: MemoryBytes::from(9_u64),
            budget: MemoryBytes::from(4_u64),
            plans: vec![id],
        },
        "MemoryBudgetExceeded stays MemoryBudgetExceeded"
    );
    assert!(
        matches!(
            RowsError::from_pipeline(
                PipelineError::SourceLanguage {
                    name: ryo_relations::description::types::LanguageName::from(
                        "missing".to_owned()
                    ),
                },
                QueryPlurality::One
            ),
            RowsError::Language { .. }
        ),
        "other admission errors map to Language"
    );
}

#[derive(Clone, Copy, Default)]
struct PlentyMemory;

impl MemoryOutboundPort for PlentyMemory {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(MemoryBytes::from(u64::MAX))
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        Ok(MemoryBytes::from(1024_u64))
    }
}

#[derive(Clone, Copy, Default)]
struct RegressionHeadings;

impl QueryHeadingsOutboundPort for RegressionHeadings {
    fn headings(&self, query: &RyoQlQuery) -> Result<Vec<Heading>, QueryHeadingsError> {
        let root_text: &str = ryo_ryoql::ryo_ql_syntax::service::root(query).into();
        if root_text.contains("filesystem.file") {
            Ok(vec![Heading::from("path")])
        } else {
            Ok(vec![
                Heading::from("id"),
                Heading::from("name"),
                Heading::from("file"),
                Heading::from("span"),
            ])
        }
    }
}

struct FullRowsEnv<Scanner, Coordinator, D, Ca, Co, L, P, R, Sc, Sr> {
    scan: core::marker::PhantomData<Scanner>,
    dictionaries: core::marker::PhantomData<(Coordinator, D)>,
    _marker: core::marker::PhantomData<(Ca, Co, L, P, R, Sc, Sr)>,
}

impl<
    Coordinator,
    Scanner,
    D: ryo_language::Dictionaries<Instruments = instrumentation::Off>,
    Ca,
    Co,
    L,
    P,
    R,
    Sc,
    Sr,
> RowsEnv for FullRowsEnv<Scanner, Coordinator, D, Ca, Co, L, P, R, Sc, Sr>
where
    Coordinator: CrossFileServicePort<
            Instruments = instrumentation::Off,
            Stores = RowsFakeStore,
            Store = RowsFakeStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FullProjector,
        >,
    Scanner: ScanServicePort<
            Instruments = instrumentation::Off,
            Store = RowsFakeStore,
            Host = RequestHosts,
            Project = FullProjectPopulation<D>,
        >,
    Ca: crate::outbound::cache::interface::CacheOutboundPort,
    Co: crate::outbound::corpus::interface::CorpusOutboundPort,
    L: LoadOutboundPort,
    P: crate::outbound::path_globs::interface::PathGlobsOutboundPort,
    R: crate::outbound::refusal::interface::RefusalOutboundPort,
    Sc: crate::outbound::scheduler::interface::SchedulerOutboundPort,
    Sr: crate::outbound::session_report::interface::SessionReportOutboundPort,
{
    type CrossFile = Coordinator;
    type Scan = Scanner;
    type Language = crate::domain::route::concepts::engine_plan::service_test::ExtLanguagePort;
    type Load = L;
    type Corpus = Co;
    type PathGlobs = P;
    type Cache = Ca;
    type SessionReport = Sr;
    type Refusal = R;
    type Scheduler = Sc;
    type Memory = PlentyMemory;
    type Headings = RegressionHeadings;
    type Instruments = instrumentation::Off;
}

#[test]
fn project_only_filesystem_file_query_returns_exact_paths_through_rows_use_case() {
    use crate::domain::route::concepts::engine_plan::service_test as full_stack;
    use crate::outbound::corpus::factory::ignore as ignore_corpus;
    use crate::outbound::corpus::types::SkippedDirectories;
    use crate::outbound::load::factory::programs as programs_load;
    use crate::outbound::path_globs::factory::globset as globset_globs;
    use ryo_language::RootPath;
    use tempfile::TempDir;

    let repo_dir = TempDir::new().expect("repo dir");
    std::fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    std::fs::write(repo_dir.path().join("README.md"), "# readme\n").expect("write README.md");
    std::fs::write(repo_dir.path().join("src/lib.ext"), "fn_alpha\n").expect("write lib.ext");
    std::fs::write(repo_dir.path().join("src/util.ext"), "fn_beta\n").expect("write util.ext");

    let query = RyoQlQuery::try_from(QueryView::from(
        "let files = select path from \"filesystem.file\";\nemit files subject path key(path);",
    ))
    .expect("project-only query parses");

    let uc = crate::factory::new((
        RowsPorts::<FullRowsEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: full_stack::build_scan_service(ryo_symbols::factory::new(instrumentation::Off)),
            cross_file: full_stack::build_cross_file_service(ryo_symbols::factory::new(
                instrumentation::Off,
            )),
            language: full_stack::ExtLanguagePort::new(),
            load: programs_load(full_stack::FullProgramsLoad, instrumentation::Off),
            corpus: ignore_corpus(
                RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
                Vec::new(),
                SkippedDirectories::default(),
                instrumentation::Off,
            ),
            path_globs: globset_globs(instrumentation::Off),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(2_u32)),
            memory: PlentyMemory,
            headings: RegressionHeadings,
        },
        instrumentation::Off,
    ))
    .bind_rows();
    let report = uc
        .rows(RunRequest {
            root: repo_dir.path().to_path_buf(),
            queries: vec![query],
            limit: RowLimit::from(20_usize),
        })
        .expect("RowsUseCase must evaluate ProjectOnly filesystem.file with 0 errors");
    assert_eq!(report.total, RowCount::from(3_usize));
    assert_eq!(report.shown, RowCount::from(3_usize));
    let mut paths: Vec<String> = report
        .rows
        .iter()
        .map(|row| {
            let Some(Slot::Value(Cell::File(path))) = row.cells.first() else {
                panic!("expected File path cell in col 0, got {:?}", row.cells);
            };
            path.as_ref().to_owned()
        })
        .collect();
    paths.sort();
    assert_eq!(
        paths,
        vec![
            "README.md".to_owned(),
            "src/lib.ext".to_owned(),
            "src/util.ext".to_owned(),
        ]
    );
}

#[test]
fn mixed_claimed_and_unclaimed_repo_runs_language_filled_query_through_rows_use_case() {
    use crate::domain::route::concepts::engine_plan::service_test as full_stack;
    use crate::outbound::corpus::factory::ignore as ignore_corpus;
    use crate::outbound::corpus::types::SkippedDirectories;
    use crate::outbound::load::factory::programs as programs_load;
    use crate::outbound::path_globs::factory::globset as globset_globs;
    use ryo_language::RootPath;
    use tempfile::TempDir;

    let repo_dir = TempDir::new().expect("repo dir");
    std::fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    std::fs::write(repo_dir.path().join("README.md"), "# docs\nnot ext\n").expect("write README");
    std::fs::write(repo_dir.path().join("src/lib.ext"), "fn_alpha fn_beta\n").expect("write lib");

    let query = RyoQlQuery::try_from(QueryView::from(
        "let funcs = select * from \"function\";\nemit funcs subject file key(span);",
    ))
    .expect("function query parses");

    let uc = crate::factory::new((
        RowsPorts::<FullRowsEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: full_stack::build_scan_service(ryo_symbols::factory::new(instrumentation::Off)),
            cross_file: full_stack::build_cross_file_service(ryo_symbols::factory::new(
                instrumentation::Off,
            )),
            language: full_stack::ExtLanguagePort::new(),
            load: programs_load(full_stack::FullProgramsLoad, instrumentation::Off),
            corpus: ignore_corpus(
                RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
                Vec::new(),
                SkippedDirectories::default(),
                instrumentation::Off,
            ),
            path_globs: globset_globs(instrumentation::Off),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(2_u32)),
            memory: PlentyMemory,
            headings: RegressionHeadings,
        },
        instrumentation::Off,
    ))
    .bind_rows();
    let report = uc
        .rows(RunRequest {
            root: repo_dir.path().to_path_buf(),
            queries: vec![query],
            limit: RowLimit::from(20_usize),
        })
        .expect("RowsUseCase must succeed on mixed claimed/unclaimed repo with 0 errors");
    assert_eq!(report.total, RowCount::from(2_usize));
    assert_eq!(report.shown, RowCount::from(2_usize));
}
