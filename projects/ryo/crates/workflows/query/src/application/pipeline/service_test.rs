//! Behavioral proofs for [`super::service::PipelineService`], bounded
//! [`super::types::SessionCache`], and all [`super::errors::PipelineError`] variants.

use super::constants::{DISK_OBSERVATION_LOG, SESSION_CACHE};
use super::errors::PipelineError;
use super::interface::{PipelineDomain, PipelineServicePort};
use super::service::{session_cache_get, session_cache_len, session_cache_put};
use super::types::{
    CaseSource, Corpus, CorpusQueryRequest, DiskObservationLog, NamedQuery, Port, SessionCache,
    Unreadable,
};
use crate::domain::admit::types::{
    HostCell, HostNumber, HostRelation, HostRow, HostRowNumber, ObservationBinding,
    ProducerSelection, QueryApplicability, SourceLanguage,
};
use crate::domain::answer_codec::types::DigestKey;
use crate::domain::decode::types::{Cell, Slot};
use crate::domain::route::concepts::engine_plan::service_test::{
    FullProjectPopulation, FullProjector,
};
use crate::domain::route::service_test::fake_store::{
    Store as FakeStore, TestTable as FakeAnswers,
};
use crate::domain::route::types::{RequestHosts, SourceText};
use crate::inbound::use_cases::query::interface::QueryFactoryServicePort as _;
use crate::inbound::use_cases::query::types::PipelineEnv;
use crate::inbound::use_cases::query::types::PipelineParts;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::selection::interface::SelectionServicePort as _;
use ryo_symbols::intern::interface::InternServicePort as _;

use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::cache::interface::CacheOutboundPort as _;
use crate::outbound::cache::types::{CacheDirectory, CacheFailure};
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::factory::ignore as ignore_corpus;
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{
    ClosedInventory, CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing,
    FileExecutable, FileOrigin, FileSize, FileStat, FileVersion, OriginatingRoot, OwnedCorpusEntry,
    OwnedFileBytes, PathList, ProjectAuthorityInputs, ReadFailure, RepositorySource, RootState,
    SkippedDirectories, Stamp, StampedEntry,
};
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{LoadGroup, LoadGroups};
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::path_globs::factory::globset as globset_globs;
use crate::outbound::path_globs::fixtures::fake::PathGlobsFake;
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use crate::outbound::path_globs::types::{Glob, GlobSchema};
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::WorkerCount;
use crate::outbound::session_report::factory::{CheckSessionLineConnection, check_session_line};
use crate::outbound::session_report::fixtures::fake::SessionReportFake;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use instrumentation::recording::Recorder;
use ryo_engine::{
    AnswerWords, ClosedPopulations, CrossFileAnswers, CrossFileEnv, CrossFileError, CrossFileParts,
    CrossFileRun, CrossFileServicePort, CrossFileSink, FileAnswers, FileRead, Handover, Handovers,
    JobRules, MissingContribution, OpenCounters, ProjectInputs, ProjectPopulation, ProviderFault,
    RuleAnswer, RuleOutcome, ScanCounters, ScanFile, ScanInputs, ScanResult, ScanServicePort,
    ScanWorkers, SerialSpread, WorkerState,
};
use ryo_language::FileTrees;
use ryo_language::{
    EntryObservation, FilePath, FileProject, GivenProjectInventory, LanguageConnection,
    LanguageError, LanguagePort, LinkedNames, ManifestReading, ObservedEntryState, ProjectAnswer,
    ProjectEntries, ProjectInventoryCompleteness, ProjectSearchScope, ProjectToRead, RootPath,
    SymbolTableService, ToolMessage, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCall, OperatorCatalogService, PrepareService,
    RelationInput, RuleOrdinal, RunService, StepNumber, StepScope, StopsService,
};
use ryo_operators::{
    prefix::interface::PrefixServicePort, worker::interface::WorkerServicePort as _,
};
use ryo_plan::lower::types::LowerParts;
use ryo_plan::passes::service::PassesService;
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
    LoadedRules, RuleCoverage, programs,
};
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::types::Relation,
    description::types::{
        HostColumnName, HostKind, HostRelationName, HostedColumn, KindVocabularies, LanguageName,
        RelationName,
    },
};
use ryo_ryoql::{ObservationName, QueryView, RyoQlQuery};
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::{
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, ShapeColumn},
    },
    tables::types::WorkerShare,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tempfile::TempDir;

/// Builds a distinct 16-byte digest key from a counter.
fn key_for(ordinal: usize) -> DigestKey {
    let mut bytes = [0_u8; 16];
    let raw = u64::try_from(ordinal).unwrap_or(u64::MAX).to_le_bytes();
    if let Some(prefix) = bytes.get_mut(..8_usize) {
        prefix.copy_from_slice(&raw);
    }
    DigestKey(bytes)
}

/// Builds a minimal `Programs` handle for cache eviction tests.
fn empty_programs() -> ryo_programs::Programs {
    programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        Vec::new(),
        Vec::new(),
    )
}

#[test]
fn session_cache_enforces_lru_cap_at_session_cache_limit() {
    let cache = SessionCache::default();
    for ordinal in 0_usize..SESSION_CACHE {
        let progs = empty_programs();
        let reqs = Arc::new(ryo_engine::ScreenRequirements::for_programs(&progs));
        session_cache_put(&cache, key_for(ordinal), progs, reqs);
    }
    assert!(
        session_cache_get(&cache, key_for(0_usize)).is_some(),
        "hot key 0 must be found and promoted to MRU"
    );
    let extra = empty_programs();
    let extra_reqs = Arc::new(ryo_engine::ScreenRequirements::for_programs(&extra));
    session_cache_put(&cache, key_for(SESSION_CACHE), extra, extra_reqs);

    assert_eq!(
        session_cache_len(&cache),
        Count::from(SESSION_CACHE),
        "SessionCache must never grow beyond SESSION_CACHE entries"
    );
    assert!(
        session_cache_get(&cache, key_for(0_usize)).is_some(),
        "recently accessed key 0 must survive LRU eviction"
    );
    assert!(
        session_cache_get(&cache, key_for(1_usize)).is_none(),
        "least-recently-used key 1 must be evicted once SESSION_CACHE is exceeded"
    );
    assert!(
        session_cache_get(&cache, key_for(SESSION_CACHE)).is_some(),
        "most recent entry must remain resident"
    );

    let obs_log = DiskObservationLog::default();
    assert!(obs_log.inner.lock().expect("unlocked").entries.is_empty());
    const {
        assert!(DISK_OBSERVATION_LOG >= 1_024_usize);
    }
}

#[test]
fn session_cache_replaces_existing_key_without_growing() {
    let cache = SessionCache::default();
    let key = key_for(7_usize);
    let p1 = empty_programs();
    let r1 = Arc::new(ryo_engine::ScreenRequirements::for_programs(&p1));
    let p2 = empty_programs();
    let r2 = Arc::new(ryo_engine::ScreenRequirements::for_programs(&p2));
    session_cache_put(&cache, key, p1, r1);
    session_cache_put(&cache, key, p2, r2);
    assert_eq!(
        session_cache_len(&cache),
        Count::from(1_usize),
        "reinserting an existing key must refresh in place without duplicating"
    );
    assert!(
        session_cache_get(&cache, key).is_some(),
        "refreshed key must remain readable"
    );
    let record = Unreadable {
        path: FilePath::from("missing.txt".to_owned()),
        reason: ReadFailure::from("denied".to_owned()),
    };
    assert_eq!(record.path.as_ref(), "missing.txt");
}

#[test]
fn pipeline_error_variants_format_and_match_exhaustively() {
    let rule = RuleId::try_from(WrittenText::from("r1".to_owned())).expect("valid rule id");
    let cases = [
        PipelineError::DuplicateHostRelation {
            name: HostRelationName::from("host_rel".to_owned()),
        },
        PipelineError::HostCellKind {
            relation: HostRelationName::from("host_rel".to_owned()),
            row: HostRowNumber::from(0_usize),
            column: HostColumnName::from("col".to_owned()),
            expected: HostKind::Text,
        },
        PipelineError::HostRowWidth {
            relation: HostRelationName::from("host_rel".to_owned()),
            row: HostRowNumber::from(0_usize),
            expected: Count::from(2_usize),
            given: Count::from(1_usize),
        },
        PipelineError::Io {
            what: Port::Corpus,
            reason: ReadFailure::from("io".to_owned()),
        },
        PipelineError::MemoryBudgetExceeded {
            used: MemoryBytes::from(200_u64),
            budget: MemoryBytes::from(100_u64),
            plans: vec![rule.clone()],
        },
        PipelineError::ObservationBindings {
            reason: Message::from("bad binding"),
        },
        PipelineError::ObservationExecution {
            reason: Message::from("obs failed"),
        },
        PipelineError::PathNotText {
            path: PathBuf::from("/non-utf8"),
        },
        PipelineError::ProjectPath {
            path: FilePath::from("bad/path".to_owned()),
        },
        PipelineError::Provider {
            provider: LanguageName::from("sample".to_owned()),
            code: ProviderFault::SpanOutsideFile,
        },
        PipelineError::TooLarge {
            size: FileSize::from(20_u64),
            budget: FileSize::from(10_u64),
        },
        PipelineError::Unrunnable {
            id: rule,
            reason: Message::from("cannot run"),
        },
    ];

    for err in cases {
        let rendered = err.to_string();
        assert!(!rendered.is_empty(), "error Display must be non-empty");
        match err {
            PipelineError::DuplicateHostRelation { .. }
            | PipelineError::HostCellKind { .. }
            | PipelineError::HostRowWidth { .. }
            | PipelineError::Io { .. }
            | PipelineError::MemoryBudgetExceeded { .. }
            | PipelineError::ObservationBindings { .. }
            | PipelineError::ObservationExecution { .. }
            | PipelineError::PathNotText { .. }
            | PipelineError::ProjectPath { .. }
            | PipelineError::Provider { .. }
            | PipelineError::TooLarge { .. }
            | PipelineError::Unrunnable { .. } => {}
            PipelineError::Execution { .. }
            | PipelineError::MissingParameter { .. }
            | PipelineError::Rule { .. }
            | PipelineError::SourceLanguage { .. } => {
                panic!("unexpected variant in exhaustiveness table");
            }
        }
    }
}

/// Minimal test doubles for end-to-end `PipelineService` cache-invalidation and soundness proofs.
#[derive(Debug)]
struct MatrixScratch;

impl WorkerState for MatrixScratch {
    fn open_counters(&self) -> OpenCounters {
        OpenCounters::default()
    }
    fn close(self) {}
}

#[derive(Clone, Debug)]
struct MatrixScan<D> {
    dictionaries: core::marker::PhantomData<fn() -> D>,
    scans: Arc<AtomicUsize>,
    action: MatrixScanAction,
}

#[derive(Clone, Debug)]
enum MatrixScanAction {
    Deliver,
    Observe(String),
    FailAfterRows(BTreeMap<String, ryo_engine::ScanError>),
}

/// Relation projector shared by scan and cross-file workers.
type FixtureProjector<I> =
    ryo_relations::FormService<ryo_relations::RowEncoder<I>, ryo_relations::RowWriterService<I>, I>;

impl<D: ryo_language::Dictionaries<Instruments = Recorder>> ScanWorkers for MatrixScan<D> {
    type Instruments = Recorder;
    type Store = FakeStore;
    type Host = RequestHosts;
    type Project =
        ProjectPopulation<FakeStore, Recorder, SymbolTableService, FixtureProjector<Recorder>, D>;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = MatrixScratch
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
        MatrixScratch
    }
}

impl<D: ryo_language::Dictionaries<Instruments = Recorder>> ScanServicePort for MatrixScan<D> {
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
        if let MatrixScanAction::Observe(extra) = &self.action {
            let _obs = file.observe.entry(Path::new(extra));
        }
        let len = match file.read {
            FileRead::Available { bytes, .. } => {
                u64::try_from(<&[u8]>::from(bytes).len()).unwrap_or(u64::MAX)
            }
            FileRead::Missing(_) | FileRead::Unreadable(_) => 0_u64,
        };
        for enabled in file.rules.rules {
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::Rows {
                    rows: FakeAnswers::from_rows(
                        vec![CellKind::Number],
                        vec![(vec![CellWord::from(len)], 1_u32, 1_u32)],
                    ),
                    words: AnswerWords::new(),
                    partial: Vec::new(),
                },
            });
        }
        let status = if let MatrixScanAction::FailAfterRows(failures) = &self.action
            && let Some(error) = failures.get(<&str>::from(file.path))
        {
            assert!(
                findings
                    .rules
                    .iter()
                    .any(|outcome| matches!(&outcome.answer, RuleAnswer::Rows { .. })),
                "the injected scan failure must follow a row answer"
            );
            Err(error.clone())
        } else {
            Ok(())
        };
        ScanResult {
            counters: ScanCounters::default(),
            status,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct MatrixLanguage;

impl LanguagePort for MatrixLanguage {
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
        _p: &ProjectToRead<'_>,
        _s: &mut ryo_language::Symbols,
        _r: &mut ryo_language::ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }
    fn project_entries(&self, _p: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }
    fn reads_manifest(&self, _p: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons::default()
    }
}

#[derive(Clone, Copy, Default)]
struct MatrixMissing;

impl MissingContribution for MatrixMissing {
    fn missing_contribution(&self, _r: &RootPath, _p: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

struct MatrixCrossFile<Backend> {
    backend: Backend,
}

struct CfEnv<Prefix, B, Trees, D>(std::marker::PhantomData<(Prefix, B, Trees, D)>);
impl<
    Prefix: PrefixServicePort + 'static,
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
> CrossFileEnv for CfEnv<Prefix, B, Trees, D>
{
    type Trees = Trees;
    type Dictionaries = D;
    type Language = MatrixLanguage;
    type Stores = FakeStore;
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
    type Missing = MatrixMissing;
    type Instruments = Recorder;
}

/// Bind the population and handover worker to the selected tree lookup.
fn matrix_cross_file<B, Trees, D>(
    budget: B,
    rec: Recorder,
    dictionaries: D,
    trees: Trees,
) -> MatrixCrossFile<
    impl CrossFileServicePort<
        Instruments = Recorder,
        Stores = FakeStore,
        Store = FakeStore,
        Dictionaries = D,
        Host = RequestHosts,
        Symbols = SymbolTableService,
        Projector = FixtureProjector<Recorder>,
    >,
>
where
    B: RuleBudgetServicePort + 'static,
    Trees: FileTrees,
    D: ryo_language::Dictionaries<Instruments = Recorder>,
{
    let backend = ryo_engine::factory::new({
        let sources = ryo_engine::ProjectSourceParts {
            language: Arc::new(MatrixLanguage),
            stores: Arc::new(FakeStore),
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
        CrossFileParts::<CfEnv<_, _, _, _>, _> {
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
            spread: SerialSpread::new(sources.instruments.clone()),
            budget,
            missing: MatrixMissing,
            trees,
            sources,
        }
    })
    .cross_file();
    MatrixCrossFile { backend }
}

impl<D, Backend> CrossFileServicePort for MatrixCrossFile<Backend>
where
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = Recorder>,
    Backend: CrossFileServicePort<
            Instruments = Recorder,
            Stores = FakeStore,
            Store = FakeStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<Recorder>,
        >,
{
    type Stores = FakeStore;
    type Dictionaries = D;
    type Store = FakeStore;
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
        FakeStore,
        Recorder,
        SymbolTableService,
        Self::Projector,
        Self::Dictionaries,
    >
    where
        O: FileProject,
    {
        let svc = &self.backend;
        svc.project_population(&empty_programs(), &[], inputs)
    }
    fn handover(
        &self,
        prefix: &FrozenDictionary,
        absent: ryo_engine::AbsentWord,
        vocabularies: &[ryo_engine::TransferVocabulary<'_>],
    ) -> Handover<Self::Store> {
        self.backend.handover(prefix, absent, vocabularies)
    }

    fn file<'a>(
        &'a self,
        handover: &'a mut Handover<Self::Store>,
    ) -> impl CrossFileSink<Self::Store, Self::Instruments> + 'a {
        self.backend.file(handover)
    }

    fn receive(&self, _h: &mut Handover<Self::Store>) {}
    fn cross_file<O>(
        &self,
        _run: CrossFileRun<'_, Self::Host, O>,
        _handovers: Handovers<Self::Store>,
        _ret: &mut ClosedPopulations<FakeAnswers>,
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

struct MatrixLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Recorder>,
    /// Recorder for merge and normalization.
    instruments: Recorder,
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for MatrixLowerEnv {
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

#[derive(Clone, Default)]
struct MatrixLoad {
    calls: Arc<AtomicUsize>,
}

fn load_matrix_group(
    group: &LoadGroup<'_>,
    lower: &impl ryo_plan::lower::interface::LowerServicePort,
    prepare: &impl ryo_operators::Prepare,
) -> LoadedRules {
    let dict_service = ryo_symbols::factory::new(instrumentation::Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let _empty = dict_service.intern(&mut dict, TextBytes::from(&[][..]));
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&[][..]));
    let mut planned = Vec::new();
    for pack in group.packs {
        for rule in pack.rules {
            planned.push(PlannedRule {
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
        indices: planned
            .iter()
            .enumerate()
            .map(|(ix, planned_rule)| (planned_rule.rule, Count::from(ix)))
            .collect(),
        relations: vec![PlanRelation {
            name: RelationName::from("filesystem.line-count".to_owned()),
            source: RelationSource::Catalog(Relation::FilesystemLineCount),
            shape: Shape::from(vec![ShapeColumn {
                name: ColumnName::from("lines".to_owned()),
                kind: CellKind::Number,
            }]),
        }],
        rules: planned,
        unplanned: Vec::new(),
    };
    let entries = plan
        .rules
        .iter()
        .map(|planned_rule| {
            let worker = [WorkerRule {
                rule: planned_rule.rule,
                given: Vec::new(),
                binding: BindingNumber(Count::from(0_usize)),
                slice: BindingSlice::Ordinary,
            }];
            let prepared = lower.logical(&plan, &worker, |logical, _| {
                prepare
                    .prepare(logical, &[], &mut dict)
                    .expect("prepare ok")
            });
            LoadEntry {
                rule: planned_rule.rule,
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
            }
        })
        .collect();
    LoadedRules {
        programs: programs(dict_service.freeze(dict), absent, vec![plan], entries),
        refused: Vec::new(),
    }
}

impl LoadOutboundPort for MatrixLoad {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let rec = Recorder::default();
        let lower = ryo_plan::factory::new(LowerParts {
            sessions: MatrixLowerEnv {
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
            .map(|group| load_matrix_group(group, &lower, &prepare))
            .collect()
    }
}

struct MatrixEnv<Coordinator, D, C, G, S, R = SessionReportFake, Ca = CacheFake, Sc = MatrixScan<D>>(
    core::marker::PhantomData<(Coordinator, D)>,
    core::marker::PhantomData<(C, G, S, R, Ca, Sc)>,
);

impl<
    Coordinator: CrossFileServicePort<
            Instruments = Recorder,
            Stores = FakeStore,
            Store = FakeStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FixtureProjector<Recorder>,
        >,
    D: ryo_language::Dictionaries<Instruments = Recorder>,
    C,
    G,
    S,
    R,
    Ca,
    Sc,
> PipelineEnv for MatrixEnv<Coordinator, D, C, G, S, R, Ca, Sc>
where
    C: CorpusOutboundPort + 'static,
    G: PathGlobsOutboundPort + 'static,
    S: SchedulerOutboundPort + 'static,
    R: SessionReportOutboundPort + 'static,
    Ca: crate::outbound::cache::interface::CacheOutboundPort + 'static,
    Sc: ScanServicePort<
            Instruments = Recorder,
            Store = FakeStore,
            Host = RequestHosts,
            Project = ProjectPopulation<
                FakeStore,
                Recorder,
                SymbolTableService,
                FixtureProjector<Recorder>,
                D,
            >,
        > + 'static,
{
    type CrossFile = Coordinator;
    type Scan = Sc;
    type Language = MatrixLanguage;
    type Load = MatrixLoad;
    type Corpus = C;
    type PathGlobs = G;
    type Cache = Ca;
    type SessionReport = R;
    type Refusal = RefusalFake;
    type Scheduler = S;
    type Instruments = Recorder;
}

struct ScriptedCorpus {
    include_walk_unread: Arc<AtomicBool>,
    unstable_reads: bool,
}

impl CorpusOutboundPort for ScriptedCorpus {
    fn root(&self) -> RootState {
        RootState::Usable
    }
    fn inventory(&self, listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        match listing {
            CorpusListing::Walked => {
                let mut entries = vec![CorpusInput::Available(OwnedCorpusEntry::Stamped(
                    StampedEntry {
                        path: FilePath::from("a.txt".to_owned()),
                        stamp: Stamp {
                            origin: FileOrigin::Given,
                            size: FileSize::from(4_u64),
                            executable: FileExecutable::PosixNotExecutable,
                        },
                    },
                ))];
                if self.include_walk_unread.load(Ordering::SeqCst) {
                    entries.push(CorpusInput::Unreadable {
                        path: FilePath::from("locked_dir".to_owned()),
                        reason: ReadFailure::from("permission denied".to_owned()),
                    });
                }
                Ok(CorpusInventory::Walked(entries))
            }
            CorpusListing::Listed(paths) => Ok(CorpusInventory::Listed {
                paths,
                overlay: Vec::new(),
            }),
        }
    }
    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let path = match entry {
            CorpusEntry::Stamped(stamped) => stamped.path.clone(),
            CorpusEntry::Listed(listed_path) => listed_path.clone(),
        };
        if self.unstable_reads {
            return Err(CorpusError::Unstable { path });
        }
        Ok(FileVersion {
            bytes: OwnedFileBytes::from(b"abcd".as_slice()),
            stamp: Stamp {
                origin: FileOrigin::Given,
                size: FileSize::from(4_u64),
                executable: FileExecutable::PosixNotExecutable,
            },
        })
    }
    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        Ok(FileStat::Found(StampedEntry {
            path: path.clone(),
            stamp: Stamp {
                origin: FileOrigin::Given,
                size: FileSize::from(4_u64),
                executable: FileExecutable::PosixNotExecutable,
            },
        }))
    }
    fn executable(&self, _path: &FilePath) -> Result<FileExecutable, ReadFailure> {
        Ok(FileExecutable::PosixNotExecutable)
    }
    fn observe_entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }
    fn observed(&self, _visit: impl FnMut(&Path, ObservedEntryState)) {}
    fn missing_contribution(&self, _r: &OriginatingRoot, _p: &FilePath) -> ReadFailure {
        ReadFailure::from("missing".to_owned())
    }
}

fn matrix_named_query() -> NamedQuery {
    let query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    ))
    .expect("query parses");
    NamedQuery {
        observations: Vec::new(),
        query,
        applicability: QueryApplicability::Always,
        parameters: BTreeMap::new(),
        include: Vec::new(),
        exclude: Vec::new(),
    }
}

#[test]
fn pipeline_retains_slot_order_and_reports_the_publication_decision() {
    use crate::domain::admit::service::AdmissionGroups;
    use crate::domain::answer_codec::{
        concepts::key_inputs::service::ProjectHasher, service::ScopeHasher,
    };
    use crate::domain::decode::concepts::batch_decode::service::SlotDecoder;
    use crate::domain::route::{
        concepts::engine_plan::service::ShardPlanner, service::OverlayMerger,
    };

    let rec = Recorder::default();
    let domain = PipelineDomain {
        groups: AdmissionGroups::new(rec.clone()),
        overlays: OverlayMerger::new(rec.clone()),
        shard_planner: ShardPlanner::new(rec.clone()),
        slot_decoder: SlotDecoder::new(rec.clone()),
        projects: ProjectHasher::new(rec.clone()),
        scopes: ScopeHasher::new(rec.clone()),
    };
    let cache = CacheFake::new();
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let parts =
        super::interface::PipelineInputs::<PipelineParts<MatrixEnv<_, _, CorpusFake, _, _>>> {
            scan: MatrixScan {
                dictionaries: core::marker::PhantomData,
                scans: Arc::clone(&scans),
                action: MatrixScanAction::Deliver,
            },
            cross_file: matrix_cross_file(
                ryo_engine::factory::new(rec.clone()).budget(),
                rec.clone(),
                ryo_symbols::factory::new(rec.clone()),
                ryo_language::testing::trees::factory::new(rec.clone()),
            ),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: globset_globs(rec.clone()),
            cache: cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: crate::outbound::scheduler::factory::rayon(
                crate::outbound::scheduler::types::WorkersAsked::from(2_u32),
                rec.clone(),
            ),
            instruments: rec,
        };
    check(
        &super::factory::new(
            parts,
            domain,
            ryo_engine::RowKeeping::OnePerKey,
            super::types::UnclaimedPolicy::Ignore,
        ),
        &cache,
        &scans,
    );
}

fn check(service: &impl PipelineServicePort, cache: &CacheFake, scans: &AtomicUsize) {
    use crate::domain::decode::types::{CellNumber, EmittedColumn, EmittedRow, RowKey};
    use ryo_tree::locate::types::{Line, LineColumn, Place};

    let valid = matrix_request(vec![("a.txt", "hello")]);
    let mut invalid = valid.clone();
    let relation = HostRelation {
        name: HostRelationName::from("meta".to_owned()),
        columns: vec![HostedColumn {
            name: HostColumnName::from("val".to_owned()),
            kind: HostKind::Number,
        }],
        rows: Vec::new(),
    };
    invalid.hosted = vec![relation.clone(), relation];
    // Admission refuses slot two before the scan for slot one finishes.
    let requests = vec![valid, invalid];
    // MatrixScan emits the byte length of the one supplied file.
    let length = Slot::Value(Cell::Number(CellNumber::from(5_i64)));
    let row = EmittedRow {
        rule: RuleId::try_from(WrittenText::from("r1".to_owned())).expect("rule id"),
        key: RowKey(vec![length.clone()]),
        subject: length.clone(),
        place: Place::At {
            line: Line::from(1_u32),
            column: LineColumn::from(1_u32),
        },
        columns: vec![EmittedColumn {
            name: ColumnName::from("lines".to_owned()),
            value: length,
        }],
    };
    let expected = vec![
        Ok(super::types::QueryReport {
            rows: vec![row],
            ..super::types::QueryReport::default()
        }),
        Err(PipelineError::DuplicateHostRelation {
            name: HostRelationName::from("meta".to_owned()),
        }),
    ];
    assert_eq!(
        service
            .execute_checked(requests.clone(), || Err("denied"))
            .results,
        expected
    );
    assert_eq!(scans.load(Ordering::SeqCst), 1);
    assert_eq!(cache.keep_calls(), 0);
    assert_eq!(cache.read().expect("denied cache").scopes, Vec::new());
    assert_eq!(
        service
            .execute_checked(requests.clone(), || Err("denied"))
            .publish_gate,
        Err("denied")
    );
    assert_eq!(scans.load(Ordering::SeqCst), 2, "denial forces a rescan");
    assert_eq!(cache.keep_calls(), 0);
    assert_eq!(cache.read().expect("second denial").scopes, Vec::new());
    assert_eq!(
        service
            .execute_checked(requests.clone(), || Ok::<(), &str>(()))
            .publish_gate,
        Ok(())
    );
    assert_eq!(scans.load(Ordering::SeqCst), 3);
    assert_eq!(cache.keep_calls(), 1);
    assert_eq!(cache.read().expect("published cache").scopes.len(), 1);

    assert_eq!(service.execute(requests), expected);
    assert_eq!(
        scans.load(Ordering::SeqCst),
        3,
        "the published slot is reusable"
    );
    assert_eq!(cache.keep_calls(), 1);
}

fn matrix_request(sources: Vec<(&str, &str)>) -> CorpusQueryRequest {
    let mut rules = BTreeMap::new();
    drop(rules.insert(
        RuleId::try_from(WrittenText::from("r1".to_owned())).expect("id"),
        matrix_named_query(),
    ));
    CorpusQueryRequest {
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
                    executable: FileExecutable::PosixNotExecutable,
                })
                .collect(),
        ),
        beside: Vec::new(),
    }
}

fn run_invalidation_pair(first: CorpusQueryRequest, second: CorpusQueryRequest) -> (usize, usize) {
    let cache = CacheFake::new();
    let make_svc = |shared_cache: CacheFake| {
        let rec = Recorder::default();
        let scans = Arc::new(AtomicUsize::new(0_usize));
        let loads = Arc::new(AtomicUsize::new(0_usize));
        let svc = crate::factory::new((
            PipelineParts::<MatrixEnv<_, _, CorpusFake, _, SchedulerFake>> {
                scan: MatrixScan {
                    dictionaries: core::marker::PhantomData,
                    scans: Arc::clone(&scans),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: matrix_cross_file(
                    ryo_engine::factory::new(rec.clone()).budget(),
                    rec.clone(),
                    ryo_symbols::factory::new(rec.clone()),
                    ryo_language::testing::trees::factory::new(rec.clone()),
                ),
                language: MatrixLanguage,
                load: MatrixLoad {
                    calls: Arc::clone(&loads),
                },
                corpus: CorpusFake::from_files(vec![CorpusFile {
                    executable: FileExecutable::PosixNotExecutable,
                    path: FilePath::from("a.txt".to_owned()),
                    bytes: OwnedFileBytes::from(b"hello".as_slice()),
                }]),
                path_globs: globset_globs(rec.clone()),
                cache: shared_cache,
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
                instruments: rec,
            },
            ryo_engine::RowKeeping::OnePerKey,
            crate::application::pipeline::types::UnclaimedPolicy::Ignore,
        ))
        .pipeline();
        (svc, loads, scans)
    };
    let (svc1, _, _) = make_svc(cache.clone());
    drop(svc1.execute(vec![first]).remove(0_usize).expect("first ok"));
    let (svc2, loads2, scans2) = make_svc(cache);
    drop(
        svc2.execute(vec![second])
            .remove(0_usize)
            .expect("second ok"),
    );
    (loads2.load(Ordering::SeqCst), scans2.load(Ordering::SeqCst))
}

#[test]
fn cache_invalidation_matrix_covers_b1_through_b3() {
    // B1: hosted relation cell edit invalidates cache.
    let mut host_a = matrix_request(vec![("a.txt", "hello")]);
    host_a.hosted = vec![HostRelation {
        name: HostRelationName::from("meta".to_owned()),
        columns: vec![HostedColumn {
            name: HostColumnName::from("val".to_owned()),
            kind: HostKind::Number,
        }],
        rows: vec![HostRow {
            cells: vec![HostCell::Number(HostNumber::from(1_i64))],
        }],
    }];
    let mut host_b = host_a.clone();
    host_b.hosted[0].rows[0].cells[0] = HostCell::Number(HostNumber::from(2_i64));
    assert_eq!(
        run_invalidation_pair(host_a, host_b),
        (1_usize, 1_usize),
        "B1 hosted edit"
    );

    // B2: observation binding producer edit invalidates cache.
    let r1 = RuleId::try_from(WrittenText::from("r1".to_owned())).expect("r1");
    let p1 = RuleId::try_from(WrittenText::from("p1".to_owned())).expect("p1");
    let p2 = RuleId::try_from(WrittenText::from("p2".to_owned())).expect("p2");
    let mut obs_a = matrix_request(vec![("a.txt", "hello")]);
    drop(obs_a.rules.insert(p1.clone(), matrix_named_query()));
    drop(obs_a.rules.insert(p2.clone(), matrix_named_query()));
    obs_a
        .rules
        .get_mut(&r1)
        .expect("r1")
        .observations
        .push(ObservationBinding {
            name: ObservationName::from("obs".to_owned()),
            output: ObservationName::from("obs".to_owned()),
            columns: vec![ColumnName::from("v".to_owned())],
            producers: ProducerSelection::Named(vec![p1]),
        });
    let mut obs_b = obs_a.clone();
    obs_b.rules.get_mut(&r1).expect("r1").observations[0].producers =
        ProducerSelection::Named(vec![p2]);
    assert_eq!(
        run_invalidation_pair(obs_a, obs_b),
        (1_usize, 1_usize),
        "B2 obs edit"
    );

    // B3: project repository, given_project_inventory, project_search_scope, Corpus mode.
    let mut repo_a = matrix_request(vec![("a.txt", "hello")]);
    repo_a.project_inputs.repository = RepositorySource::Disk(PathBuf::from("/repo-a"));
    let mut repo_b = repo_a.clone();
    repo_b.project_inputs.repository = RepositorySource::Disk(PathBuf::from("/repo-b"));
    assert_eq!(
        run_invalidation_pair(repo_a, repo_b),
        (1_usize, 1_usize),
        "B3 repo"
    );

    let mut inv_a = matrix_request(vec![("a.txt", "hello")]);
    inv_a.given_project_inventory = GivenProjectInventory {
        entries: vec![EntryObservation {
            path: FilePath::from("a.txt".to_owned()),
            state: ObservedEntryState::File,
        }],
        completeness: ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
    };
    let mut inv_b = inv_a.clone();
    inv_b.given_project_inventory.completeness = ProjectInventoryCompleteness::Partial;
    assert_eq!(
        run_invalidation_pair(inv_a, inv_b),
        (1_usize, 1_usize),
        "B3 inventory"
    );

    let scope_a = matrix_request(vec![("a.txt", "hello")]);
    let mut scope_b = scope_a.clone();
    scope_b.project_search_scope =
        ProjectSearchScope::Declared(vec![FilePath::from("sub".to_owned())]);
    assert_eq!(
        run_invalidation_pair(scope_a, scope_b),
        (1_usize, 1_usize),
        "B3 scope"
    );

    let given_req = matrix_request(vec![("a.txt", "hello")]);
    let mut disk_req = given_req.clone();
    disk_req.corpus = Corpus::Disk(CorpusListing::Walked);
    assert_eq!(
        run_invalidation_pair(given_req, disk_req),
        (1_usize, 1_usize),
        "B3 mode"
    );
}

#[test]
fn cache_invalidation_matrix_covers_b4_and_b5() {
    // B5: reversed Corpus::Given paths canonicalize and hit warm cache.
    let fwd = matrix_request(vec![("a.txt", "a"), ("b.txt", "bb")]);
    let rev = matrix_request(vec![("b.txt", "bb"), ("a.txt", "a")]);
    assert_eq!(
        run_invalidation_pair(fwd, rev),
        (0_usize, 0_usize),
        "B5 canonical order"
    );

    // B4: unsorted beside overlay matched reliably by literal include glob via real globset.
    let r1 = RuleId::try_from(WrittenText::from("r1".to_owned())).expect("r1");
    let mut beside_req = matrix_request(vec![("z.txt", "zzz"), ("m.txt", "mm")]);
    beside_req.beside = vec![CaseSource {
        path: FilePath::from("a_extra.txt".to_owned()),
        text: SourceText::from("123456"),
        executable: FileExecutable::PosixNotExecutable,
    }];
    beside_req
        .rules
        .get_mut(&r1)
        .expect("r1")
        .include
        .push(Glob::try_from(GlobSchema::from("a_extra.txt".to_owned())).expect("glob"));
    let rec = Recorder::default();
    let svc = crate::factory::new((
        PipelineParts::<MatrixEnv<_, _, CorpusFake, _, SchedulerFake>> {
            scan: MatrixScan {
                dictionaries: core::marker::PhantomData,
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: matrix_cross_file(
                ryo_engine::factory::new(rec.clone()).budget(),
                rec.clone(),
                ryo_symbols::factory::new(rec.clone()),
                ryo_language::testing::trees::factory::new(rec.clone()),
            ),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: globset_globs(rec.clone()),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            instruments: rec,
        },
        ryo_engine::RowKeeping::OnePerKey,
        crate::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();
    let rep = svc
        .execute(vec![beside_req])
        .remove(0_usize)
        .expect("beside ok");
    let nums: Vec<i64> = rep
        .rows
        .iter()
        .filter_map(|row| match row.subject {
            Slot::Value(Cell::Number(num)) => Some(i64::from(num)),
            Slot::Value(
                Cell::File(_) | Cell::Node(_) | Cell::Span(_) | Cell::Symbol(_) | Cell::Flag(_),
            )
            | Slot::Nothing => None,
        })
        .collect();
    assert_eq!(nums, vec![6_i64], "B4 unsorted beside literal glob");
}

#[test]
fn soundness_matrix_covers_m1_and_m3() {
    let cache = CacheFake::new();
    let include_unread = Arc::new(AtomicBool::new(true));
    let mut disk_req = matrix_request(Vec::new());
    disk_req.corpus = Corpus::Disk(CorpusListing::Walked);
    let run_scripted = |shared_cache: CacheFake, inc: Arc<AtomicBool>, unstable: bool| {
        let rec = Recorder::default();
        let scans = Arc::new(AtomicUsize::new(0_usize));
        let svc = crate::factory::new((
            PipelineParts::<MatrixEnv<_, _, ScriptedCorpus, _, SchedulerFake>> {
                scan: MatrixScan {
                    dictionaries: core::marker::PhantomData,
                    scans: Arc::clone(&scans),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: matrix_cross_file(
                    ryo_engine::factory::new(rec.clone()).budget(),
                    rec.clone(),
                    ryo_symbols::factory::new(rec.clone()),
                    ryo_language::testing::trees::factory::new(rec.clone()),
                ),
                language: MatrixLanguage,
                load: MatrixLoad::default(),
                corpus: ScriptedCorpus {
                    include_walk_unread: inc,
                    unstable_reads: unstable,
                },
                path_globs: globset_globs(rec.clone()),
                cache: shared_cache,
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
                instruments: rec,
            },
            ryo_engine::RowKeeping::OnePerKey,
            crate::application::pipeline::types::UnclaimedPolicy::Ignore,
        ))
        .pipeline();
        let rep = svc
            .execute(vec![disk_req.clone()])
            .remove(0_usize)
            .expect("ok");
        (rep, scans.load(Ordering::SeqCst))
    };

    // M1: walk-time unread must not be baked into cached scope entry.
    let (cold_rep, cold_scans) = run_scripted(cache.clone(), Arc::clone(&include_unread), false);
    assert_eq!((cold_scans, cold_rep.unread.len()), (1_usize, 1_usize));
    include_unread.store(false, Ordering::SeqCst);
    let (warm_rep, warm_scans) = run_scripted(cache, Arc::clone(&include_unread), false);
    assert_eq!(
        (warm_scans, warm_rep.unread.len()),
        (0_usize, 0_usize),
        "M1"
    );

    // M3: Unstable read must never publish to cache.
    let unstable_cache = CacheFake::new();
    let (unstable_rep, _) = run_scripted(
        unstable_cache.clone(),
        Arc::new(AtomicBool::new(false)),
        true,
    );
    assert_eq!(unstable_rep.unread.len(), 1_usize);
    assert!(unstable_cache.read().expect("read").scopes.is_empty(), "M3");
}

#[test]
fn soundness_matrix_covers_m2_and_m4() {
    // M2: out-of-inventory disk observation invalidates warm cache when file is created on disk.
    let temp = TempDir::new().expect("temp dir");
    fs::write(temp.path().join("src.txt"), b"hello").expect("write src.txt");
    let m2_cache = CacheFake::new();
    let run_disk_obs = |shared_cache: CacheFake| {
        let rec = Recorder::default();
        let scans = Arc::new(AtomicUsize::new(0_usize));
        let root = RootPath::from(temp.path().to_string_lossy().into_owned());
        let svc = crate::factory::new((
            PipelineParts::<MatrixEnv<_, _, _, _, SchedulerFake>> {
                scan: MatrixScan {
                    dictionaries: core::marker::PhantomData,
                    scans: Arc::clone(&scans),
                    action: MatrixScanAction::Observe("outside.txt".to_owned()),
                },
                cross_file: matrix_cross_file(
                    ryo_engine::factory::new(rec.clone()).budget(),
                    rec.clone(),
                    ryo_symbols::factory::new(rec.clone()),
                    ryo_language::testing::trees::factory::new(rec.clone()),
                ),
                language: MatrixLanguage,
                load: MatrixLoad::default(),
                corpus: ignore_corpus(root, Vec::new(), SkippedDirectories::default(), rec.clone()),
                path_globs: globset_globs(rec.clone()),
                cache: shared_cache,
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
                instruments: rec,
            },
            ryo_engine::RowKeeping::OnePerKey,
            crate::application::pipeline::types::UnclaimedPolicy::Ignore,
        ))
        .pipeline();
        let mut req = matrix_request(Vec::new());
        req.corpus = Corpus::Disk(CorpusListing::Listed(PathList::from(vec![FilePath::from(
            "src.txt".to_owned(),
        )])));
        req.root = temp.path().to_path_buf();
        drop(svc.execute(vec![req]).remove(0_usize).expect("disk obs ok"));
        scans.load(Ordering::SeqCst)
    };
    assert_eq!(run_disk_obs(m2_cache.clone()), 1_usize);
    assert_eq!(run_disk_obs(m2_cache.clone()), 0_usize);
    fs::write(temp.path().join("outside.txt"), b"present").expect("create outside.txt");
    assert_eq!(run_disk_obs(m2_cache), 1_usize, "M2 disk obs invalidation");

    // M4: cache.keep error records Refused on query.query.keep and surfaces reason in session report.
    let rec = Recorder::default();
    let report_conn = CheckSessionLineConnection::new();
    let failing_keep = CacheFake::failing_keep(CacheError::Unwritable {
        directory: CacheDirectory::from(PathBuf::from("/readonly")),
        reason: CacheFailure::from("disk full"),
    });
    let svc = crate::factory::new((
        PipelineParts::<MatrixEnv<_, _, CorpusFake, PathGlobsFake, SchedulerFake, _>> {
            scan: MatrixScan {
                dictionaries: core::marker::PhantomData,
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: matrix_cross_file(
                ryo_engine::factory::new(rec.clone()).budget(),
                rec.clone(),
                ryo_symbols::factory::new(rec.clone()),
                ryo_language::testing::trees::factory::new(rec.clone()),
            ),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: PathGlobsFake,
            cache: failing_keep,
            session_report: check_session_line(report_conn.clone(), rec.clone()),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            instruments: rec.clone(),
        },
        ryo_engine::RowKeeping::OnePerKey,
        crate::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();
    drop(
        svc.execute(vec![matrix_request(vec![("a.txt", "ok")])])
            .remove(0_usize)
            .expect("failed keep returns rows"),
    );
    let snap = rec.snapshot().expect("balanced spans");
    let refused_keep: u64 = snap
        .threads
        .values()
        .filter_map(|thread| thread.points.get("query.query.keep"))
        .filter_map(|point| point.outcomes.get("refused"))
        .sum();
    assert_eq!(refused_keep, 1_u64, "M4 keep refused outcome");
    let mut formatted = Vec::new();
    report_conn.write(&mut formatted).expect("write report");
    assert!(
        String::from_utf8(formatted)
            .expect("utf8")
            .contains("disk full"),
        "M4 keep failure reason surfaced in session report"
    );
}

struct FullPipelineEnv<Scanner, Coordinator, D, Ca, Co, L, P, R, Sc, Sr> {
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
> PipelineEnv for FullPipelineEnv<Scanner, Coordinator, D, Ca, Co, L, P, R, Sc, Sr>
where
    Coordinator: CrossFileServicePort<
            Instruments = instrumentation::Off,
            Stores = FakeStore,
            Store = FakeStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FullProjector,
        >,
    Scanner: ScanServicePort<
            Instruments = instrumentation::Off,
            Store = FakeStore,
            Host = RequestHosts,
            Project = FullProjectPopulation<D>,
        >,
    Ca: crate::outbound::cache::interface::CacheOutboundPort,
    Co: CorpusOutboundPort,
    L: LoadOutboundPort,
    P: PathGlobsOutboundPort,
    R: crate::outbound::refusal::interface::RefusalOutboundPort,
    Sc: SchedulerOutboundPort,
    Sr: SessionReportOutboundPort,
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
    type Instruments = instrumentation::Off;
}

fn full_disk_request(repo: &Path, rule_name: &str, query: RyoQlQuery) -> CorpusQueryRequest {
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        RuleId::try_from(WrittenText::from(rule_name.to_owned())).expect("rule id"),
        NamedQuery {
            observations: Vec::new(),
            query,
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
        },
    );
    CorpusQueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: repo.to_path_buf(),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    }
}

#[test]
fn project_only_filesystem_file_query_returns_exact_paths_through_pipeline() {
    use crate::domain::route::concepts::engine_plan::service_test as full_stack;

    let repo_dir = TempDir::new().expect("repo dir");
    fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    fs::write(repo_dir.path().join("README.md"), "# readme\n").expect("write README.md");
    fs::write(repo_dir.path().join("src/lib.ext"), "fn_alpha\n").expect("write lib.ext");
    fs::write(repo_dir.path().join("src/util.ext"), "fn_beta\n").expect("write util.ext");

    let query = RyoQlQuery::try_from(QueryView::from(
        "let files = select path from \"filesystem.file\";\nemit files subject path key(path);",
    ))
    .expect("project-only query parses");

    let svc = crate::factory::new((
        PipelineParts::<FullPipelineEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: full_stack::build_scan_service(ryo_symbols::factory::new(instrumentation::Off)),
            cross_file: full_stack::build_cross_file_service(ryo_symbols::factory::new(
                instrumentation::Off,
            )),
            language: full_stack::ExtLanguagePort::new(),
            load: crate::outbound::load::factory::programs(
                full_stack::FullProgramsLoad,
                instrumentation::Off,
            ),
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
            instruments: instrumentation::Off,
        },
        ryo_engine::RowKeeping::OnePerKey,
        crate::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();
    let report = svc
        .execute(vec![full_disk_request(repo_dir.path(), "all_files", query)])
        .remove(0_usize)
        .expect("PipelineService must evaluate ProjectOnly filesystem.file with 0 errors");
    assert!(report.unknowns.is_empty(), "0 unknowns expected");
    assert!(report.skipped.is_empty(), "0 skipped expected");
    let mut paths: Vec<String> = report
        .rows
        .iter()
        .map(|row| {
            let Slot::Value(Cell::File(path)) = &row.subject else {
                panic!("expected File subject cell, got {:?}", row.subject);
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
fn mixed_claimed_and_unclaimed_repo_runs_language_filled_query_through_pipeline() {
    use crate::domain::route::concepts::engine_plan::service_test as full_stack;

    let repo_dir = TempDir::new().expect("repo dir");
    fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    fs::write(repo_dir.path().join("README.md"), "# docs\nnot ext code\n")
        .expect("write README.md");
    fs::write(repo_dir.path().join("src/lib.ext"), "fn_alpha fn_beta\n").expect("write lib.ext");

    let query = RyoQlQuery::try_from(QueryView::from(
        "let funcs = select * from \"function\";\nemit funcs subject file key(span);",
    ))
    .expect("function query parses");

    let svc = crate::factory::new((
        PipelineParts::<FullPipelineEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: full_stack::build_scan_service(ryo_symbols::factory::new(instrumentation::Off)),
            cross_file: full_stack::build_cross_file_service(ryo_symbols::factory::new(
                instrumentation::Off,
            )),
            language: full_stack::ExtLanguagePort::new(),
            load: crate::outbound::load::factory::programs(
                full_stack::FullProgramsLoad,
                instrumentation::Off,
            ),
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
            instruments: instrumentation::Off,
        },
        ryo_engine::RowKeeping::OnePerKey,
        crate::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();
    let report = svc
        .execute(vec![full_disk_request(
            repo_dir.path(),
            "all_functions",
            query,
        )])
        .remove(0_usize)
        .expect("mixed claimed/unclaimed repo must succeed with 0 errors");
    assert!(report.unknowns.is_empty(), "0 unknowns expected");
    assert!(report.skipped.is_empty(), "0 skipped expected");
    assert_eq!(report.rows.len(), 2_usize);
    let mut names: Vec<String> = report
        .rows
        .iter()
        .map(|row| {
            let Slot::Value(Cell::File(path)) = &row.subject else {
                panic!("expected File subject cell, got {:?}", row.subject);
            };
            assert_eq!(path.as_ref(), "src/lib.ext");
            row.columns
                .iter()
                .find(|col| col.name.as_ref() == "name")
                .map(|col| {
                    let Slot::Value(Cell::Symbol(sym)) = &col.value else {
                        panic!("expected Symbol name column, got {:?}", col.value);
                    };
                    sym.as_ref().to_owned()
                })
                .expect("name column present")
        })
        .collect();
    names.sort();
    assert_eq!(names, vec!["fn_alpha".to_owned(), "fn_beta".to_owned()]);
}

/// Recording `SessionReportOutboundPort` handle backed by a shared `Arc<Mutex<Vec<RoundTally>>>`.
#[derive(Clone, Default)]
struct SharedRoundRecorder(Arc<std::sync::Mutex<Vec<crate::RoundTally>>>);

impl SessionReportOutboundPort for SharedRoundRecorder {
    fn round(&self, tally: &crate::RoundTally) {
        self.0
            .lock()
            .expect("round recorder lock")
            .push(tally.clone());
    }
}

/// Spy wrapping any `Scan` service to record every `ScanWorkers::open` call's `WorkerShare`.
struct RecordingScan<S> {
    inner: S,
    open_shares: Arc<std::sync::Mutex<Vec<usize>>>,
}

impl<S: ScanWorkers> ScanWorkers for RecordingScan<S> {
    type Instruments = S::Instruments;
    type Store = S::Store;
    type Host = S::Host;
    type Project = S::Project;
    type Shared<'p>
        = S::Shared<'p>
    where
        Self::Host: 'p;
    type Scratch<'s>
        = S::Scratch<'s>
    where
        Self: 's;

    fn share<'p>(&self, inputs: ScanInputs<'p, Self::Host>) -> Self::Shared<'p>
    where
        Self::Host: 'p,
    {
        self.inner.share(inputs)
    }

    fn open<'s, 'p>(
        &'s self,
        shared: &'s Self::Shared<'p>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        Self::Host: 'p,
    {
        self.open_shares
            .lock()
            .expect("open_shares lock")
            .push(usize::from(share.0));
        self.inner.open(shared, share, rules)
    }
}

impl<S: ScanServicePort> ScanServicePort for RecordingScan<S> {
    fn scan<'s, X, O>(
        &'s self,
        file: ScanFile<'_, Self::Project, O>,
        scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        cross_file: &mut X,
    ) -> ScanResult
    where
        X: CrossFileSink<Self::Store, Self::Instruments>,
        O: FileProject,
    {
        self.inner.scan(file, scratch, findings, cross_file)
    }
}

struct RecordingPipelineEnv<Coordinator, D, S, Ca, Co, L, P, R, Sc, Sr> {
    dictionaries: core::marker::PhantomData<(Coordinator, D)>,
    scan: core::marker::PhantomData<S>,
    ports: core::marker::PhantomData<(Ca, Co, L, P, R, Sc, Sr)>,
}

impl<
    Coordinator: CrossFileServicePort<
            Instruments = instrumentation::Off,
            Stores = FakeStore,
            Store = FakeStore,
            Dictionaries = D,
            Host = RequestHosts,
            Symbols = SymbolTableService,
            Projector = FullProjector,
        >,
    D: ryo_language::Dictionaries<Instruments = instrumentation::Off>,
    S,
    Ca,
    Co,
    L,
    P,
    R,
    Sc,
    Sr,
> PipelineEnv for RecordingPipelineEnv<Coordinator, D, S, Ca, Co, L, P, R, Sc, Sr>
where
    S: ScanServicePort<
            Instruments = instrumentation::Off,
            Store = FakeStore,
            Host = RequestHosts,
            Project = ProjectPopulation<
                FakeStore,
                instrumentation::Off,
                SymbolTableService,
                FixtureProjector<instrumentation::Off>,
                D,
            >,
        >,
    Ca: crate::outbound::cache::interface::CacheOutboundPort,
    Co: CorpusOutboundPort,
    L: LoadOutboundPort,
    P: PathGlobsOutboundPort,
    R: crate::outbound::refusal::interface::RefusalOutboundPort,
    Sc: SchedulerOutboundPort,
    Sr: SessionReportOutboundPort,
{
    type CrossFile = Coordinator;
    type Scan = S;
    type Language = crate::domain::route::concepts::engine_plan::service_test::ExtLanguagePort;
    type Load = L;
    type Corpus = Co;
    type PathGlobs = P;
    type Cache = Ca;
    type SessionReport = Sr;
    type Refusal = R;
    type Scheduler = Sc;
    type Instruments = instrumentation::Off;
}

#[test]
fn pipeline_caches_screen_requirements_propagates_round_tally_and_reuses_worker_scratch() {
    use crate::domain::route::concepts::engine_plan::service_test as full_stack;

    let repo_dir = TempDir::new().expect("repo dir");
    fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    for idx in 0_usize..12_usize {
        fs::write(
            repo_dir.path().join(format!("src/file_{idx:02}.ext")),
            format!("fn_worker_{idx:02}\n"),
        )
        .expect("write source file");
    }

    let query = RyoQlQuery::try_from(QueryView::from(
        "let funcs = select * from \"function\";\nemit funcs subject file key(span);",
    ))
    .expect("function query parses");

    let open_shares = Arc::new(std::sync::Mutex::new(Vec::new()));
    let rounds = SharedRoundRecorder::default();
    let svc = crate::factory::new((
        PipelineParts::<RecordingPipelineEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: RecordingScan {
                inner: full_stack::build_scan_service(ryo_symbols::factory::new(
                    instrumentation::Off,
                )),
                open_shares: Arc::clone(&open_shares),
            },
            cross_file: full_stack::build_cross_file_service(ryo_symbols::factory::new(
                instrumentation::Off,
            )),
            language: full_stack::ExtLanguagePort::new(),
            load: crate::outbound::load::factory::programs(
                full_stack::FullProgramsLoad,
                instrumentation::Off,
            ),
            corpus: ignore_corpus(
                RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
                Vec::new(),
                SkippedDirectories::default(),
                instrumentation::Off,
            ),
            path_globs: globset_globs(instrumentation::Off),
            cache: CacheFake::new(),
            session_report: rounds.clone(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(2_u32)),
            instruments: instrumentation::Off,
        },
        ryo_engine::RowKeeping::OnePerKey,
        crate::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();

    let first = svc
        .execute(vec![full_disk_request(
            repo_dir.path(),
            "all_functions",
            query.clone(),
        )])
        .remove(0_usize)
        .expect("first run succeeds");
    assert_eq!(first.rows.len(), 12_usize);
    {
        let recorded_shares = open_shares.lock().expect("shares lock");
        assert_eq!(
            *recorded_shares,
            vec![2_usize, 2_usize],
            "12 files on 2 workers must open ScanScratch exactly 2 times with WorkerShare(2)"
        );
    }

    fs::write(repo_dir.path().join("src/file_00.ext"), "fn_edited_00\n").expect("edit file");
    let second = svc
        .execute(vec![full_disk_request(
            repo_dir.path(),
            "all_functions",
            query,
        )])
        .remove(0_usize)
        .expect("second run succeeds");
    assert_eq!(second.rows.len(), 12_usize);

    let tallies = rounds.0.lock().expect("tallies lock");
    assert_eq!(tallies.len(), 2_usize);
    assert!(
        usize::from(tallies[0].requirement_programs) > 0_usize,
        "cold run must derive and report requirement_programs > 0 in RoundTally"
    );
    assert!(
        usize::from(tallies[0].requirement_bindings) > 0_usize,
        "cold run must report requirement_bindings > 0 in RoundTally"
    );
    assert_eq!(
        usize::from(tallies[1].requirement_programs),
        0_usize,
        "second run must reuse cached Arc<ScreenRequirements> from SessionCache (0 new derivations)"
    );
    assert!(
        usize::from(tallies[1].requirement_bindings) > 0_usize,
        "second run must still report prepared requirement_bindings > 0"
    );
}

#[test]
fn merge_walk_unread_sorts_by_path_and_deduplicates() {
    use super::service::merge_walk_unread;
    use super::types::{QueryReport, Unread};
    use crate::outbound::corpus::types::ReadFailure;

    let mut report = QueryReport {
        unread: vec![Unread {
            path: FilePath::from("z.txt".to_owned()),
            reason: ReadFailure::from("unreadable".to_owned()),
        }],
        ..QueryReport::default()
    };
    merge_walk_unread(
        &mut report,
        &[
            Unread {
                path: FilePath::from("a.txt".to_owned()),
                reason: ReadFailure::from("walk err".to_owned()),
            },
            Unread {
                path: FilePath::from("z.txt".to_owned()),
                reason: ReadFailure::from("unreadable".to_owned()),
            },
        ],
    );
    let paths: Vec<&str> = report
        .unread
        .iter()
        .map(|entry| entry.path.as_ref())
        .collect();
    assert_eq!(
        paths,
        vec!["a.txt", "z.txt"],
        "merge_walk_unread must sort deterministically by path and deduplicate"
    );
}

#[test]
fn unclaimed_files_respect_unclaimed_policy_and_relation_provenance() {
    use super::types::{UnclaimedPolicy, Unread};
    use crate::domain::route::concepts::engine_plan::service_test as full_stack;
    use crate::outbound::corpus::types::ReadFailure;
    use ryo_engine::RowKeeping;

    let repo_dir = TempDir::new().expect("tempdir");
    fs::write(repo_dir.path().join("notes.txt"), "plain text\n").expect("write unclaimed");

    let build_pipeline = |policy: UnclaimedPolicy| {
        let parts = PipelineParts::<RecordingPipelineEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: RecordingScan {
                inner: full_stack::build_scan_service(ryo_symbols::factory::new(
                    instrumentation::Off,
                )),
                open_shares: Arc::new(std::sync::Mutex::new(Vec::new())),
            },
            cross_file: full_stack::build_cross_file_service(ryo_symbols::factory::new(
                instrumentation::Off,
            )),
            language: full_stack::ExtLanguagePort::new(),
            load: crate::outbound::load::factory::programs(
                full_stack::FullProgramsLoad,
                instrumentation::Off,
            ),
            corpus: ignore_corpus(
                RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
                Vec::new(),
                SkippedDirectories::default(),
                instrumentation::Off,
            ),
            path_globs: globset_globs(instrumentation::Off),
            cache: CacheFake::new(),
            session_report: SharedRoundRecorder::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            instruments: instrumentation::Off,
        };
        let keeping = match policy {
            UnclaimedPolicy::Ignore => RowKeeping::OnePerKey,
            UnclaimedPolicy::Report => RowKeeping::EveryRow,
        };
        crate::factory::new((parts, keeping, policy)).pipeline()
    };

    let lang_query = RyoQlQuery::try_from(QueryView::from(
        "let funcs = select * from \"function\";\nemit funcs subject file key(span);",
    ))
    .expect("language query parses");
    let fs_query = RyoQlQuery::try_from(QueryView::from(
        "let fs = select * from \"filesystem.file\";\nemit fs subject file key(file);",
    ))
    .expect("filesystem query parses");

    let query_rep = build_pipeline(UnclaimedPolicy::Ignore)
        .execute(vec![full_disk_request(
            repo_dir.path(),
            "lang_rule",
            lang_query.clone(),
        )])
        .remove(0_usize)
        .expect("query run succeeds");
    assert!(
        query_rep.unread.is_empty(),
        "QueryUseCase / SDK must not leak unclaimed files into QueryReport.unread: {:?}",
        query_rep.unread
    );

    let rows_svc = build_pipeline(UnclaimedPolicy::Report);
    let rows_lang_rep = rows_svc
        .execute(vec![full_disk_request(
            repo_dir.path(),
            "lang_rule",
            lang_query,
        )])
        .remove(0_usize)
        .expect("rows lang run succeeds");
    assert_eq!(
        rows_lang_rep.unread,
        vec![Unread {
            path: FilePath::from("notes.txt".to_owned()),
            reason: ReadFailure::from("no linked language reads this file".to_owned()),
        }],
        "RowsUseCase reports unclaimed files with explicit non-empty reason for language queries"
    );

    let rows_fs_rep = rows_svc
        .execute(vec![full_disk_request(
            repo_dir.path(),
            "fs_rule",
            fs_query,
        )])
        .remove(0_usize)
        .expect("rows fs run succeeds");
    assert!(
        rows_fs_rep.unread.is_empty(),
        "filesystem-only queries must not report unclaimed files as unread: {:?}",
        rows_fs_rep.unread
    );
}

#[test]
fn split_cut_cross_file_rules_with_distinct_include_globs_isolate_frontiers() {
    use crate::domain::route::concepts::engine_plan::service_test as full_stack;
    use crate::{Glob, GlobSchema};

    let repo_dir = TempDir::new().expect("repo dir");
    fs::create_dir_all(repo_dir.path().join("src/a")).expect("create src/a");
    fs::create_dir_all(repo_dir.path().join("src/b")).expect("create src/b");
    fs::write(repo_dir.path().join("src/a/one.ext"), "fn_in_a\n").expect("write a/one.ext");
    fs::write(repo_dir.path().join("src/b/two.ext"), "fn_in_b\n").expect("write b/two.ext");

    // Split-cut query joining per-file `function` with cross-file `filesystem.file`.
    let split_query = RyoQlQuery::try_from(QueryView::from(
        "let funcs = select file, name, span from \"function\";\n\
         let files = select path from \"filesystem.file\";\n\
         let joined = select f.file, f.name, f.span from funcs f join files p on f.file = p.path;\n\
         emit joined subject file key(span);",
    ))
    .expect("split-cut query parses");

    let mut rules = BTreeMap::new();
    let _prev_a = rules.insert(
        RuleId::try_from(WrittenText::from("only_a".to_owned())).expect("rule id"),
        NamedQuery {
            observations: Vec::new(),
            query: split_query.clone(),
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: vec![Glob::try_from(GlobSchema::from("src/a/**".to_owned())).expect("glob a")],
            exclude: Vec::new(),
        },
    );
    let _prev_b = rules.insert(
        RuleId::try_from(WrittenText::from("only_b".to_owned())).expect("rule id"),
        NamedQuery {
            observations: Vec::new(),
            query: split_query,
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: vec![Glob::try_from(GlobSchema::from("src/b/**".to_owned())).expect("glob b")],
            exclude: Vec::new(),
        },
    );
    let request = CorpusQueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: repo_dir.path().to_path_buf(),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    };

    let svc = crate::factory::new((
        PipelineParts::<FullPipelineEnv<_, _, _, _, _, _, _, _, _, _>> {
            scan: full_stack::build_scan_service(ryo_symbols::factory::new(instrumentation::Off)),
            cross_file: full_stack::build_cross_file_service(ryo_symbols::factory::new(
                instrumentation::Off,
            )),
            language: full_stack::ExtLanguagePort::new(),
            load: crate::outbound::load::factory::programs(
                full_stack::FullProgramsLoad,
                instrumentation::Off,
            ),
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
            instruments: instrumentation::Off,
        },
        ryo_engine::RowKeeping::OnePerKey,
        crate::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();

    let report = svc
        .execute(vec![request])
        .remove(0_usize)
        .expect("split-cut rules with distinct include globs must execute cleanly");
    assert!(
        report.unknowns.is_empty(),
        "0 unknowns expected, got {:?}",
        report.unknowns
    );
    let mut hits: Vec<(String, String)> = report
        .rows
        .iter()
        .map(|row| {
            let Slot::Value(Cell::File(path)) = &row.subject else {
                panic!("expected File subject cell, got {:?}", row.subject);
            };
            (row.rule.to_string(), path.as_ref().to_owned())
        })
        .collect();
    hits.sort();
    assert_eq!(
        hits,
        vec![
            ("only_a".to_owned(), "src/a/one.ext".to_owned()),
            ("only_b".to_owned(), "src/b/two.ext".to_owned()),
        ]
    );
}

struct SecondReadUnstableCorpus {
    reads: Arc<AtomicUsize>,
    fail_on_call: usize,
}

impl CorpusOutboundPort for SecondReadUnstableCorpus {
    fn inventory(&self, _listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        Ok(CorpusInventory::Walked(vec![CorpusInput::Available(
            OwnedCorpusEntry::Stamped(StampedEntry {
                path: FilePath::from("src.txt".to_owned()),
                stamp: Stamp {
                    origin: FileOrigin::Given,
                    size: FileSize::from(4_u64),
                    executable: FileExecutable::PosixNotExecutable,
                },
            }),
        )]))
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let call = self.reads.fetch_add(1_usize, Ordering::SeqCst);
        let path = match entry {
            CorpusEntry::Listed(path) => path.clone(),
            CorpusEntry::Stamped(stamped) => stamped.path.clone(),
        };
        if call == self.fail_on_call {
            return Err(CorpusError::Unstable { path });
        }
        Ok(FileVersion {
            bytes: OwnedFileBytes::from(&b"body"[..]),
            stamp: Stamp {
                origin: FileOrigin::Given,
                size: FileSize::from(4_u64),
                executable: FileExecutable::PosixNotExecutable,
            },
        })
    }

    fn root(&self) -> RootState {
        RootState::Usable
    }

    fn missing_contribution(&self, _root: &OriginatingRoot, _path: &FilePath) -> ReadFailure {
        ReadFailure::from("missing".to_owned())
    }

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        Ok(FileStat::Found(StampedEntry {
            path: path.clone(),
            stamp: Stamp {
                origin: FileOrigin::Given,
                size: FileSize::from(4_u64),
                executable: FileExecutable::PosixNotExecutable,
            },
        }))
    }

    fn executable(&self, _path: &FilePath) -> Result<FileExecutable, ReadFailure> {
        Ok(FileExecutable::PosixNotExecutable)
    }

    fn observe_entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }

    fn observed(&self, _visit: impl FnMut(&Path, ObservedEntryState)) {}
}

struct DiscardTestCache;

impl crate::outbound::cache::interface::CacheOutboundPort for DiscardTestCache {
    fn persistence(&self) -> crate::outbound::cache::types::CachePersistence {
        crate::outbound::cache::types::CachePersistence::Discard
    }

    fn read(&self) -> Result<crate::outbound::cache::types::Kept, CacheError> {
        Ok(crate::outbound::cache::types::Kept::default())
    }

    fn keep(&self, _updates: &crate::outbound::cache::types::Kept) -> Result<(), CacheError> {
        Ok(())
    }
}

#[test]
fn on_disk_worker_unstable_read_surfaces_unread_and_skips_cache_publish() {
    let mut disk_req = matrix_request(Vec::new());
    disk_req.corpus = Corpus::Disk(CorpusListing::Walked);

    // CachePersistence::Discard: zero upfront reads, worker reads once (call 0) and surfaces Unstable as unread.
    let discard_reads = Arc::new(AtomicUsize::new(0_usize));
    let discard_rec = Recorder::default();
    let discard_svc = crate::factory::new((
        PipelineParts::<
            MatrixEnv<
                _,
                _,
                SecondReadUnstableCorpus,
                _,
                SchedulerFake,
                SessionReportFake,
                DiscardTestCache,
            >,
        > {
            scan: MatrixScan {
                dictionaries: core::marker::PhantomData,
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: matrix_cross_file(
                ryo_engine::factory::new(discard_rec.clone()).budget(),
                discard_rec.clone(),
                ryo_symbols::factory::new(discard_rec.clone()),
                ryo_language::testing::trees::factory::new(discard_rec.clone()),
            ),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: SecondReadUnstableCorpus {
                reads: Arc::clone(&discard_reads),
                fail_on_call: 0_usize,
            },
            path_globs: globset_globs(discard_rec.clone()),
            cache: DiscardTestCache,
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            instruments: discard_rec,
        },
        ryo_engine::RowKeeping::OnePerKey,
        crate::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();
    let discard_report = discard_svc
        .execute(vec![disk_req.clone()])
        .remove(0_usize)
        .expect("ok");
    assert_eq!(discard_reads.load(Ordering::SeqCst), 1_usize);
    assert_eq!(discard_report.unread.len(), 1_usize);

    // CachePersistence::Active: unified stat-only admission performs ZERO upfront reads; worker
    // reads once on cache miss (call 0 fails Unstable) -> surfaced as unread and NOT published.
    let active_reads = Arc::new(AtomicUsize::new(0_usize));
    let active_cache = CacheFake::new();
    let active_rec = Recorder::default();
    let active_svc = crate::factory::new((
        PipelineParts::<MatrixEnv<_, _, SecondReadUnstableCorpus, _, SchedulerFake>> {
            scan: MatrixScan {
                dictionaries: core::marker::PhantomData,
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: matrix_cross_file(
                ryo_engine::factory::new(active_rec.clone()).budget(),
                active_rec.clone(),
                ryo_symbols::factory::new(active_rec.clone()),
                ryo_language::testing::trees::factory::new(active_rec.clone()),
            ),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: SecondReadUnstableCorpus {
                reads: Arc::clone(&active_reads),
                fail_on_call: 0_usize,
            },
            path_globs: globset_globs(active_rec.clone()),
            cache: active_cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            instruments: active_rec,
        },
        ryo_engine::RowKeeping::OnePerKey,
        crate::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();
    let active_report = active_svc
        .execute(vec![disk_req])
        .remove(0_usize)
        .expect("ok");
    assert_eq!(active_reads.load(Ordering::SeqCst), 1_usize);
    assert_eq!(active_report.unread.len(), 1_usize);
    assert!(
        active_cache.read().expect("read").scopes.is_empty(),
        "worker-time Unstable read must skip cache publish"
    );
}

#[derive(Clone, Copy)]
enum SecondReadDivergence {
    Deleted,
    Mutated,
}

fn synthetic_disk_origin() -> FileOrigin {
    use crate::outbound::corpus::types::{
        DeviceNumber, DiskMode, FileIdentity, InodeNumber, Nanoseconds,
    };
    FileOrigin::Disk {
        identity: FileIdentity {
            device: DeviceNumber::from(1_u64),
            inode: InodeNumber::from(42_u64),
        },
        modified: Nanoseconds::from(1_000_u64),
        changed: Nanoseconds::from(1_000_u64),
        mode: DiskMode::Unsupported,
    }
}

struct SecondReadDivergingCorpus {
    reads: Arc<AtomicUsize>,
    mode: SecondReadDivergence,
}

impl CorpusOutboundPort for SecondReadDivergingCorpus {
    fn inventory(&self, _listing: CorpusListing) -> Result<CorpusInventory, CorpusError> {
        Ok(CorpusInventory::Walked(vec![CorpusInput::Available(
            OwnedCorpusEntry::Stamped(StampedEntry {
                path: FilePath::from("src.txt".to_owned()),
                stamp: Stamp {
                    origin: synthetic_disk_origin(),
                    size: FileSize::from(4_u64),
                    executable: FileExecutable::PosixNotExecutable,
                },
            }),
        )]))
    }

    fn read(&self, entry: CorpusEntry<'_>) -> Result<FileVersion, CorpusError> {
        let call = self.reads.fetch_add(1_usize, Ordering::SeqCst);
        let path = match entry {
            CorpusEntry::Listed(path) => path.clone(),
            CorpusEntry::Stamped(stamped) => stamped.path.clone(),
        };
        if call >= 1_usize {
            return match self.mode {
                SecondReadDivergence::Deleted => Err(CorpusError::Missing {
                    path,
                    reason: ReadFailure::from("deleted after admission".to_owned()),
                }),
                SecondReadDivergence::Mutated => Ok(FileVersion {
                    bytes: OwnedFileBytes::from(&b"DIFF"[..]),
                    stamp: Stamp {
                        origin: synthetic_disk_origin(),
                        size: FileSize::from(4_u64),
                        executable: FileExecutable::PosixNotExecutable,
                    },
                }),
            };
        }
        match self.mode {
            SecondReadDivergence::Deleted => Err(CorpusError::Missing {
                path,
                reason: ReadFailure::from("deleted after admission".to_owned()),
            }),
            SecondReadDivergence::Mutated => Ok(FileVersion {
                bytes: OwnedFileBytes::from(&b"DIFF5"[..]),
                stamp: Stamp {
                    origin: synthetic_disk_origin(),
                    size: FileSize::from(5_u64),
                    executable: FileExecutable::PosixNotExecutable,
                },
            }),
        }
    }

    fn root(&self) -> RootState {
        RootState::Usable
    }

    fn missing_contribution(&self, _root: &OriginatingRoot, _path: &FilePath) -> ReadFailure {
        ReadFailure::from("missing".to_owned())
    }

    fn stat(&self, path: &FilePath) -> Result<FileStat, CorpusError> {
        Ok(FileStat::Found(StampedEntry {
            path: path.clone(),
            stamp: Stamp {
                origin: synthetic_disk_origin(),
                size: FileSize::from(4_u64),
                executable: FileExecutable::PosixNotExecutable,
            },
        }))
    }

    fn executable(&self, _path: &FilePath) -> Result<FileExecutable, ReadFailure> {
        Ok(FileExecutable::PosixNotExecutable)
    }

    fn observe_entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }

    fn observed(&self, _visit: impl FnMut(&Path, ObservedEntryState)) {}
}

#[test]
fn on_disk_deleted_or_mutated_between_admission_and_scan_skips_cache_publish() {
    let mut disk_req = matrix_request(Vec::new());
    disk_req.corpus = Corpus::Disk(CorpusListing::Walked);

    for mode in [SecondReadDivergence::Deleted, SecondReadDivergence::Mutated] {
        let reads = Arc::new(AtomicUsize::new(0_usize));
        let cache = CacheFake::new();
        let rec = Recorder::default();
        let svc = crate::factory::new((
            PipelineParts::<MatrixEnv<_, _, SecondReadDivergingCorpus, _, SchedulerFake>> {
                scan: MatrixScan {
                    dictionaries: core::marker::PhantomData,
                    scans: Arc::new(AtomicUsize::new(0_usize)),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: matrix_cross_file(
                    ryo_engine::factory::new(rec.clone()).budget(),
                    rec.clone(),
                    ryo_symbols::factory::new(rec.clone()),
                    ryo_language::testing::trees::factory::new(rec.clone()),
                ),
                language: MatrixLanguage,
                load: MatrixLoad::default(),
                corpus: SecondReadDivergingCorpus {
                    reads: Arc::clone(&reads),
                    mode,
                },
                path_globs: globset_globs(rec.clone()),
                cache: cache.clone(),
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
                instruments: rec,
            },
            ryo_engine::RowKeeping::OnePerKey,
            crate::application::pipeline::types::UnclaimedPolicy::Ignore,
        ))
        .pipeline();
        let report = svc
            .execute(vec![disk_req.clone()])
            .remove(0_usize)
            .expect("ok");
        assert_eq!(reads.load(Ordering::SeqCst), 1_usize);
        assert_eq!(report.unread.len(), 1_usize);
        assert!(
            cache.read().expect("read").scopes.is_empty(),
            "admission-to-scan divergence must skip cache publish"
        );
    }
}

#[test]
fn unified_stat_admission_reads_once_on_cold_miss_and_zero_times_on_warm_hit() {
    let dir = TempDir::new().expect("tempdir");
    let file_path = dir.path().join("src.txt");
    fs::write(&file_path, b"hello world\n").expect("write src.txt");

    let shared_cache = CacheFake::new();
    let run_once = |cache: CacheFake| {
        let rec = Recorder::default();
        let scans = Arc::new(AtomicUsize::new(0_usize));
        let root = RootPath::from(dir.path().to_string_lossy().into_owned());
        let svc = crate::factory::new((
            PipelineParts::<MatrixEnv<_, _, _, _, SchedulerFake>> {
                scan: MatrixScan {
                    dictionaries: core::marker::PhantomData,
                    scans: Arc::clone(&scans),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: matrix_cross_file(
                    ryo_engine::factory::new(rec.clone()).budget(),
                    rec.clone(),
                    ryo_symbols::factory::new(rec.clone()),
                    ryo_language::testing::trees::factory::new(rec.clone()),
                ),
                language: MatrixLanguage,
                load: MatrixLoad::default(),
                corpus: ignore_corpus(root, Vec::new(), SkippedDirectories::default(), rec.clone()),
                path_globs: globset_globs(rec.clone()),
                cache,
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
                instruments: rec.clone(),
            },
            ryo_engine::RowKeeping::OnePerKey,
            crate::application::pipeline::types::UnclaimedPolicy::Ignore,
        ))
        .pipeline();
        let mut req = matrix_request(Vec::new());
        req.corpus = Corpus::Disk(CorpusListing::Walked);
        req.root = dir.path().to_path_buf();
        let report = svc.execute(vec![req]).remove(0_usize).expect("ok");
        let snap = rec.snapshot().expect("balanced spans");
        let read_calls: u64 = snap
            .threads
            .values()
            .filter_map(|thread| thread.points.get("query.query.read"))
            .map(|pt| pt.calls)
            .sum();
        (report, scans.load(Ordering::SeqCst), read_calls)
    };

    // Cold run: stat-admit performs 0 upfront reads; worker reads file ONCE.
    let (cold_report, cold_scans, cold_reads) = run_once(shared_cache.clone());
    assert_eq!(cold_scans, 1_usize);
    assert_eq!(
        cold_reads, 1_u64,
        "cold miss must read each disk file exactly once"
    );
    assert_eq!(cold_report.rows.len(), 1_usize);

    // Warm run: identical stat/stamp hits cache with 0 reads and 0 scans.
    let (warm_report, warm_scans, warm_reads) = run_once(shared_cache.clone());
    assert_eq!(warm_scans, 0_usize, "warm hit must skip worker scan");
    assert_eq!(warm_reads, 0_u64, "warm hit must not read disk file bytes");
    assert_eq!(warm_report.rows, cold_report.rows);

    // Edited file: stamp changes -> cache miss, reads file ONCE, updates report.
    fs::write(&file_path, b"hello updated world!\n").expect("update src.txt");
    let (edited_report, edited_scans, edited_reads) = run_once(shared_cache);
    assert_eq!(edited_scans, 1_usize, "edited file must invalidate cache");
    assert_eq!(
        edited_reads, 1_u64,
        "edited file miss must read exactly once"
    );
    assert_ne!(edited_report.rows, cold_report.rows);
    check_given_corpus_edits();
}

/// Cover equal-length in-memory edits independently of filesystem metadata.
fn check_given_corpus_edits() {
    // Same-size FileOrigin::Given corpus entries must hash their actual content so Active cache
    // never serves stale findings when bytes change at identical length and permissions.
    let given_cache = CacheFake::new();
    let run_given = |body: &[u8]| {
        let rec = Recorder::default();
        let scans = Arc::new(AtomicUsize::new(0_usize));
        let svc = crate::factory::new((
            PipelineParts::<MatrixEnv<_, _, CorpusFake, _, SchedulerFake>> {
                scan: MatrixScan {
                    dictionaries: core::marker::PhantomData,
                    scans: Arc::clone(&scans),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: matrix_cross_file(
                    ryo_engine::factory::new(rec.clone()).budget(),
                    rec.clone(),
                    ryo_symbols::factory::new(rec.clone()),
                    ryo_language::testing::trees::factory::new(rec.clone()),
                ),
                language: MatrixLanguage,
                load: MatrixLoad::default(),
                corpus: CorpusFake::from_files(vec![CorpusFile {
                    executable: FileExecutable::PosixNotExecutable,
                    path: FilePath::from("mem.txt".to_owned()),
                    bytes: OwnedFileBytes::from(body),
                }]),
                path_globs: globset_globs(rec.clone()),
                cache: given_cache.clone(),
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
                instruments: rec,
            },
            ryo_engine::RowKeeping::OnePerKey,
            crate::application::pipeline::types::UnclaimedPolicy::Ignore,
        ))
        .pipeline();
        let mut req = matrix_request(Vec::new());
        req.corpus = Corpus::Disk(CorpusListing::Walked);
        let report = svc.execute(vec![req]).remove(0_usize).expect("given ok");
        (report, scans.load(Ordering::SeqCst))
    };
    let (given_first, first_scans) = run_given(b"hello");
    assert_eq!(first_scans, 1_usize);
    let (given_same, same_scans) = run_given(b"hello");
    assert_eq!(
        same_scans, 0_usize,
        "identical Given bytes must hit Active cache"
    );
    assert_eq!(given_same.rows, given_first.rows);
    let (given_diff, diff_scans) = run_given(b"HELLO");
    assert_eq!(
        diff_scans, 1_usize,
        "same-size different Given bytes must NOT collide in Active cache"
    );
    assert_eq!(given_diff.rows.len(), 1_usize);
}

#[test]
fn physical_project_cross_file_lazy_read_records_failures_and_digest_mismatches() {
    use crate::domain::answer_codec::service::digest_bytes;
    use crate::domain::answer_codec::types::{EncodedSlice, ExecutableFlagTag, FileModeBits};
    use crate::domain::route::types::{ByteLength, FileIndex};
    use ryo_engine::{CrossFileSource as _, ExecutablePermission, ProjectSource};
    use ryo_language::SourcePath;

    for mode in [SecondReadDivergence::Deleted, SecondReadDivergence::Mutated] {
        let reads = Arc::new(AtomicUsize::new(1_usize));
        let corpus = SecondReadDivergingCorpus {
            reads: Arc::clone(&reads),
            mode,
        };
        let path = FilePath::from("src.txt".to_owned());
        let held_files = vec![super::types::HeldFile {
            path: path.clone(),
            source: super::types::HeldSource::OnDisk {
                entry: OwnedCorpusEntry::Stamped(StampedEntry {
                    path: path.clone(),
                    stamp: Stamp {
                        origin: synthetic_disk_origin(),
                        size: FileSize::from(4_u64),
                        executable: FileExecutable::PosixNotExecutable,
                    },
                }),
                length: ByteLength::from(4_u64),
            },
            failure: None,
            executable: ExecutablePermission::NotExecutable,
            mode_bits: FileModeBits(0_u32),
            executable_tag: ExecutableFlagTag(2_u8),
            content: digest_bytes(EncodedSlice(b"body")),
        }];
        let obs = DiskObservationLog::default();
        let scope = ProjectSearchScope::default();
        let scanned_digests = BTreeMap::from([(
            FileIndex::from(0_usize),
            digest_bytes(EncodedSlice(b"body")),
        )]);
        let project = super::service::PhysicalProject {
            corpus: &corpus,
            search_scope: &scope,
            observations: &obs,
            slot_files: &held_files,
            disk_access: super::types::DiskAccess::Permitted,
            scanned_digests: &scanned_digests,
        };
        let got = project.read_bytes(SourcePath::from("src.txt"));
        assert_eq!(got, ProjectSource::Unavailable);
        let recorded = obs.inner.lock().expect("lock");
        assert!(
            recorded
                .read_failures
                .contains_key(&FileIndex::from(0_usize)),
            "cross-file lazy read divergence must be recorded for unread & cache-publish skip"
        );
    }
}

#[test]
fn giant_file_gate_caps_concurrency_drains_deferred_and_recovers_on_panic() {
    use super::types::GiantFileGate;
    use crate::domain::route::types::FileIndex;
    use std::sync::{Barrier, Mutex};

    let gate = Arc::new(GiantFileGate::new(Count::from(2_usize)));
    let in_flight = Arc::new(AtomicUsize::new(0_usize));
    let peak = Arc::new(AtomicUsize::new(0_usize));
    let seen = Arc::new(Mutex::new(Vec::<FileIndex>::new()));
    let start_barrier = Arc::new(Barrier::new(8_usize));

    std::thread::scope(|scope| {
        for worker in 0_usize..8_usize {
            let gate = Arc::clone(&gate);
            let in_flight = Arc::clone(&in_flight);
            let peak = Arc::clone(&peak);
            let seen = Arc::clone(&seen);
            let start_barrier = Arc::clone(&start_barrier);
            let _handle = scope.spawn(move || {
                let _wait = start_barrier.wait();
                let record = |idx: FileIndex| {
                    let current = in_flight.fetch_add(1_usize, Ordering::SeqCst) + 1_usize;
                    let _prev_peak = peak.fetch_max(current, Ordering::SeqCst);
                    std::thread::yield_now();
                    seen.lock().expect("seen lock").push(idx);
                    let _prev_flight = in_flight.fetch_sub(1_usize, Ordering::SeqCst);
                };
                for round in 0_usize..3_usize {
                    let file_index = FileIndex::from(worker * 3_usize + round);
                    if let Some(permit) = gate.try_enter() {
                        record(file_index);
                        drop(permit);
                    } else {
                        gate.defer(file_index);
                    }
                    if let Some(admitted) = gate.try_take_deferred() {
                        record(admitted.file_index);
                        drop(admitted.permit);
                    }
                }
                while let Some(admitted) = gate.wait_take_deferred() {
                    record(admitted.file_index);
                    drop(admitted.permit);
                }
            });
        }
    });

    assert!(
        peak.load(Ordering::SeqCst) <= 2_usize,
        "peak concurrent giant-file permits must never exceed limit"
    );
    let mut processed = seen.lock().expect("seen lock").clone();
    processed.sort_unstable();
    let expected: Vec<FileIndex> = (0_usize..24_usize).map(FileIndex::from).collect();
    assert_eq!(
        processed, expected,
        "every giant file must run exactly once"
    );

    // Verify RAII drop releases the permit cleanly even across an unwinding panic.
    let single_gate = GiantFileGate::new(Count::from(1_usize));
    let panic_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _permit = single_gate.try_enter().expect("initial permit");
        assert!(single_gate.try_enter().is_none(), "second permit blocked");
        panic!("simulated worker panic");
    }));
    let Err(payload) = panic_res;
    assert_eq!(
        payload.downcast_ref::<&str>(),
        Some(&"simulated worker panic")
    );
    let recovered = single_gate.try_enter();
    assert!(
        recovered.is_some(),
        "permit must be released on drop even after panic"
    );
}

#[derive(Clone, Debug)]
struct OverBudgetScan<D>(core::marker::PhantomData<fn() -> D>);

impl<D: ryo_language::Dictionaries<Instruments = Recorder>> ScanWorkers for OverBudgetScan<D> {
    type Instruments = Recorder;
    type Store = FakeStore;
    type Host = RequestHosts;
    type Project =
        ProjectPopulation<FakeStore, Recorder, SymbolTableService, FixtureProjector<Recorder>, D>;
    type Shared<'p>
        = ()
    where
        Self::Host: 'p;
    type Scratch<'s>
        = MatrixScratch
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
        MatrixScratch
    }
}

impl<D: ryo_language::Dictionaries<Instruments = Recorder>> ScanServicePort for OverBudgetScan<D> {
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
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::Refused(ryo_engine::FileRefusal::OverBudget),
            });
        }
        ScanResult {
            counters: ScanCounters::default(),
            status: Ok(()),
        }
    }
}

#[test]
fn scan_failure_after_rows_rejects_request_without_cache_publish() {
    let rec = Recorder::default();
    let cache = CacheFake::new();
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let failure = ryo_engine::ScanError::Walk(ryo_language::WalkError::Library);
    let svc = crate::factory::new((
        PipelineParts::<MatrixEnv<_, _, CorpusFake, _, SchedulerFake>> {
            scan: MatrixScan {
                dictionaries: core::marker::PhantomData,
                scans: Arc::clone(&scans),
                action: MatrixScanAction::FailAfterRows(BTreeMap::from([
                    ("a.txt".to_owned(), failure.clone()),
                    ("z.txt".to_owned(), ryo_engine::ScanError::NotDelivered),
                ])),
            },
            cross_file: matrix_cross_file(
                ryo_engine::factory::new(rec.clone()).budget(),
                rec.clone(),
                ryo_symbols::factory::new(rec.clone()),
                ryo_language::testing::trees::factory::new(rec.clone()),
            ),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: globset_globs(rec.clone()),
            cache: cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(2_u32)),
            instruments: rec.clone(),
        },
        ryo_engine::RowKeeping::OnePerKey,
        crate::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();
    let err = svc
        .execute(vec![matrix_request(vec![
            ("z.txt", "later"),
            ("a.txt", "first"),
        ])])
        .remove(0_usize)
        .expect_err("a failed scan must invalidate rows already emitted");
    assert_eq!(scans.load(Ordering::SeqCst), 2_usize);
    assert!(
        matches!(&err, PipelineError::Execution { reason } if reason.as_ref().contains("a.txt") && reason.as_ref().contains(&failure.to_string())),
        "expected the scan failure in the execution diagnostic, got {err:?}"
    );
    assert!(
        cache.read().expect("cache read").scopes.is_empty(),
        "rows from a failed scan must never reach the cache"
    );

    let counted: u64 = rec
        .snapshot()
        .expect("failed job measurements closed")
        .threads
        .values()
        .filter_map(|thread| thread.points.get("query.query.job"))
        .filter_map(|point| point.counts.get("rows_in"))
        .sum();
    assert_eq!(counted, 2, "count both files even when their scans fail");

    let batch = svc.execute(vec![
        matrix_request(vec![("z.txt", "retry")]),
        matrix_request(vec![("ok.txt", "independent")]),
    ]);
    assert!(
        matches!(batch.as_slice(), [Err(PipelineError::Execution { .. }), Ok(report)] if report.rows.len() == 1),
        "a failed request cannot suppress a successful sibling"
    );
    assert_eq!(scans.load(Ordering::SeqCst), 4, "retry ran a fresh scan");
}

#[test]
fn refuses_over_budget_without_panic_or_cache_publish() {
    let rec = Recorder::default();
    let cache = CacheFake::new();
    let trees = ryo_language::testing::trees::factory::new(rec.clone());
    let svc = crate::factory::new((
        PipelineParts::<
            MatrixEnv<
                _,
                _,
                CorpusFake,
                _,
                SchedulerFake,
                SessionReportFake,
                CacheFake,
                OverBudgetScan<_>,
            >,
        > {
            scan: OverBudgetScan(core::marker::PhantomData),
            cross_file: matrix_cross_file(
                ryo_engine::factory::new(rec.clone()).budget(),
                rec.clone(),
                ryo_symbols::factory::new(rec.clone()),
                trees,
            ),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: globset_globs(rec.clone()),
            cache: cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            instruments: rec,
        },
        ryo_engine::RowKeeping::OnePerKey,
        crate::application::pipeline::types::UnclaimedPolicy::Ignore,
    ))
    .pipeline();
    let err = svc
        .execute(vec![matrix_request(vec![("a.txt", "hello")])])
        .remove(0_usize)
        .expect_err("FileRefusal::OverBudget must fail closed through PipelineService");
    assert!(
        matches!(&err, PipelineError::Execution { reason } if !reason.as_ref().is_empty()),
        "expected PipelineError::Execution for OverBudget refusal, got {err:?}"
    );
    assert!(
        cache.read().expect("cache read").scopes.is_empty(),
        "OverBudget refusal must never publish to cache"
    );
}

#[test]
fn compute_closed_project_needs_gates_notes_and_manifests_to_supplying_languages_only() {
    use super::service::{ClosedProjectNeeds, compute_closed_project_needs};
    use crate::domain::route::concepts::engine_plan::service_test as full_stack;
    use ryo_engine::{BindingPlace, ClosedRule, RowKeeping};
    use ryo_language::LanguagePort as _;
    use ryo_operators::{PlanNodeId, PreparedProgram, RelationInput, RuleOrdinal};
    use ryo_programs::{
        Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
        ProgramBase, programs,
    };
    use ryo_relations::description::types::RelationName;
    use ryo_symbols::lookup::types::{FrozenDictionary, TextId};

    let lang_port = full_stack::ExtLanguagePort::new();
    let connections = lang_port.connections();
    let make_programs = |base_name: &str| {
        let ord = RuleOrdinal::from(0_u32);
        programs(
            FrozenDictionary::default(),
            TextId::from(0_u32),
            Vec::new(),
            vec![LoadEntry {
                rule: ord,
                result: Ok(AdmittedRule {
                    plan: PreparedProgram::default(),
                    bases: Box::from([ProgramBase {
                        name: RelationName::from(base_name.to_owned()),
                        input: RelationInput::from(0_u32),
                        node: PlanNodeId::from(0_u32),
                    }]),
                    hosted: Box::new([]),
                    admission: Admission {
                        file_cells: HostFiles::Unkeyed,
                        sliced_host: HostSlicing::Unsliced,
                        file_inventory: InventoryNeed::Unneeded,
                        layout: LayoutUse::Unproved,
                    },
                    coverage: Vec::new(),
                }),
            }],
        )
    };
    let closed = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::OnePerKey,
    }];

    // Closed rule reading only filesystem.file needs neither notes nor manifests.
    let fs_progs = make_programs("filesystem.file");
    assert_eq!(
        compute_closed_project_needs(&closed, &fs_progs, connections),
        ClosedProjectNeeds::default(),
        "filesystem.file closed rule must not request ProjectNotes or manifests"
    );

    // Closed rule reading source-dependency requests notes ONLY for languages that actually
    // supply source-dependency (ExtLanguagePort's project engine declines source-dependency).
    let dep_progs = make_programs("source-dependency");
    let dep_needs = compute_closed_project_needs(&closed, &dep_progs, connections);
    assert!(
        dep_needs.notes_languages.is_empty() && dep_needs.manifest_languages.is_empty(),
        "languages whose project engine declines source-dependency must not collect notes"
    );

    // Empty closed_rules never requests notes or manifests.
    assert_eq!(
        compute_closed_project_needs(&[], &dep_progs, connections),
        ClosedProjectNeeds::default()
    );
}

/// Fill a session past its limit and report the number of retained admissions.
pub(crate) fn retained_admissions() -> i64 {
    let cache = SessionCache::default();
    let dummy = empty_programs();
    for idx in 0_usize..SESSION_CACHE.saturating_add(4_usize) {
        let reqs = Arc::new(ryo_engine::ScreenRequirements::for_programs(&dummy));
        session_cache_put(&cache, key_for(idx), dummy.clone(), reqs);
    }
    i64::try_from(usize::from(session_cache_len(&cache))).unwrap_or(i64::MAX)
}
