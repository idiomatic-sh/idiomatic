//! Behavioral proofs for [`super::service::PipelineService`], bounded
//! [`super::types::SessionCacheState`], and all [`super::errors::PipelineError`] variants.
use super::concepts::slot_observer::factory as slot_observer_factory;
use super::constants::{
    DISK_OBSERVATION_LOG, FNV1A_OFFSET_BASIS, FNV1A_PRIME, MAX_CONCURRENT_GIANT_FILES,
    MAX_SCAN_SHARDS, SESSION_CACHE,
};
use super::errors::PipelineError;
use super::interface::{BatchServicePort, CheckedPipelineServicePort as _};
use super::service;
use super::types::CorpusQueryRequests;
use super::types::{
    CaseSource, CheckedBatchResult, CorePipelineParts, Corpus, CorpusQueryRequest,
    DiskObservationLog, Engines, GiantGateState, Inventory, Loading, MaxConcurrentGiantFiles,
    MaxScanShards, NamedQuery, PipelineAdmission as ScopeAdmission, PipelineAnswers,
    PipelineDomain, PipelineReport, PipelineRouting, Planning, Port, RecordedObservations,
    Reporting, RuleSelection, ScopeKeys, SelectedCache, SelectedCorpus, SelectedRefusal,
    SelectedRuntime, SelectedSessionReport, SelectedStorage, SessionCache, SessionCacheState,
    UnclaimedPolicy, Unread,
};
use crate::cases_test::full_stack::FullProgramsLoad;
use crate::cases_test::language::{EmptyLinkedProject, EmptyWalk};
use crate::cases_test::route as route_factory;
use crate::cases_test::scheduled_corpus::{self, EditClock, ScheduledCorpus};
use crate::cases_test::tables::{Store as FakeStore, TestTable as FakeAnswers};
use crate::cases_test::{catalog, engine, full_stack, plan};
use crate::domain::admit::factory as admit_factory;
use crate::domain::admit::types::{
    HostCell, HostNumber, HostRelation, HostRow, HostRowNumber, ObservationBinding,
    ProducerSelection, QueryApplicability, SourceLanguage,
};
use crate::domain::answer_codec::concepts::key_inputs::factory as key_inputs_factory;
use crate::domain::answer_codec::factory as answer_codec_factory;
use crate::domain::answer_codec::types::DigestKey;
use crate::domain::decode::concepts::batch_decode::factory as batch_decode_factory;
use crate::domain::decode::factory as decode_factory;
use crate::domain::decode::types::{
    CellNumber, DecodedAnswer, DecodedCell, EmittedColumn, EmittedRow, RowKey, SkipReason, Slot,
};
use crate::domain::route::concepts::engine_plan::factory as engine_plan_factory;
use crate::domain::route::interface::RouteServicePort;
use crate::domain::route::types::{FileIndex, SourceText};
use crate::outbound::cache::adapters::file::factory as file_cache;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BuildIdentity, BuildIdentityLookup, CacheBuild, CacheDirectory, CacheFailure, CacheLocation,
    CachePersistence, Kept, KeptRecord,
};
use crate::outbound::corpus::adapters::ignore::factory as ignore_corpus;
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::fixtures::fake::CorpusFake;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{
    ClosedInventory, ConsultedAncestor, CorpusEntry, CorpusFile, CorpusInput, CorpusInventory,
    CorpusListing, FileExecutable, FileOrigin, FileSize, FileStat, FileVersion, InodeNumber,
    OwnedCorpusEntry, OwnedFileBytes, PathList, ProjectAuthorityInputs, ReadFailure,
    RepositorySource, RequestRoot, RootState, SkippedDirectories as SkippedDirs, Stamp,
    StampedEntry,
};
use crate::outbound::load::adapters::programs::factory as programs_load;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{
    LoadGroup, LoadGroups, LoadPackFault, PackCachePolicy, PackKeyBytes,
};
use crate::outbound::path_globs::adapters::globset::factory as globset_globs;
use crate::outbound::path_globs::fixtures::fake::PathGlobsFake;
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use crate::outbound::path_globs::types::{Glob, GlobSchema};
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::refusal::interface::RefusalOutboundPort;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::adapters::rayon_over::factory as rayon_scheduler;
use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::{SelectedScheduler, WorkerCount, WorkersAsked};
use crate::outbound::session_report::adapters::check_session_line::factory as check_session_report;
use crate::outbound::session_report::fixtures::fake::SessionReportFake;
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use crate::outbound::session_report::types::SessionReportText;
use crate::outbound::session_report::types::{FormattedSessionReport, RoundTally};
use core::marker::PhantomData;
use core::ops::RangeInclusive;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_engine::answers::types::{AbsentWord, AnswerWords, RowKeeping};
use ryo_engine::cross_file::errors::CrossFileError;
use ryo_engine::cross_file::interface::{
    CrossFileServicePort, CrossFileSessionServicePort, ProjectSessionServicePort,
};
use ryo_engine::cross_file::types::{
    ClosedPopulations, CrossFileAnswers, CrossFileRun, Handover, Handovers, ProjectInputs,
    RequestDependencies, RequestFile, RequestUnread, TransferVocabulary,
};
use ryo_engine::host_tables::interface::HostTablesServicePort;
use ryo_engine::missing::interface::MissingServicePort as MissingContribution;
use ryo_engine::project_tables::interface::ProjectTablesServicePort;
use ryo_engine::scan::concepts::catalog_snapshot::interface::CatalogSnapshotServicePort as _;
use ryo_engine::scan::errors::{FileRefusal, ScanError};
use ryo_engine::scan::interface::{
    CrossFileSinkServicePort as CrossFileSink, ScanPreparationServicePort, ScanServicePort,
    ScanSessionServicePort, ScanWorkersServicePort as ScanWorkers,
    WorkerStateServicePort as WorkerState,
};
use ryo_engine::scan::types::{
    FileAnswers, FileRead, JobRules, OpenCounters, RequestPlace, RuleAnswer, RuleOutcome,
    ScanCounters, ScanFile, ScanInputs, ScanResult,
};
use ryo_engine::screen::types::ScreenRequirements;
use ryo_engine::source_read::interface::SourceReadServicePort as CrossFileSource;
use ryo_engine::source_read::types::ProjectSource;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    DependencyFingerprint, EntryObservation, FilePath, GivenProjectInventory, ObservedEntryState,
    ProjectDependency, ProjectDependencyState, ProjectEntries, ProjectInventoryCompleteness,
    ProjectSearchScope, RootPath, SourcePath, ToolMessage,
};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::vocabulary::types::{LinkedNames, UnknownReasons};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::LanguageConnection;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::interface::PrepareServicePort as Prepare;
use ryo_operators::prepare::types::{RuleOrdinal, StepScope};
use ryo_operators::steps::types::{RelationInput, StepNumber};
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, LogicalInputs, Plan, PlannedRule, WorkerRule,
};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::LoadedRuleGroups;
use ryo_programs::load::types::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    LoadedRules, ProgramParts, Programs, RuleCoverage,
};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation, KindVocabularies,
    RelationName,
};
use ryo_ryoql::query_tokens::types::{ObservationName, QueryView};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, ShapeColumn};
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::locate::types::{Line, LineColumn, Place};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Condvar, Mutex};
use tempfile::TempDir;

trait TestExecute {
    fn execute(
        &self,
        requests: Vec<CorpusQueryRequest>,
    ) -> Vec<Result<PipelineReport, PipelineError>>;
}

impl<P: BatchServicePort> TestExecute for P {
    fn execute(
        &self,
        requests: Vec<CorpusQueryRequest>,
    ) -> Vec<Result<PipelineReport, PipelineError>> {
        P::Checked::from((self, || Ok::<(), ()>(())))
            .execute_checked(CorpusQueryRequests(requests))
            .results
    }
}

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
fn empty_programs() -> Programs {
    Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: Vec::new(),
        rules: Vec::new(),
    })
}

#[test]
fn session_cache_enforces_lru_cap_at_session_cache_limit() {
    let _owned_cache = SessionCache {
        entries: Mutex::new(SessionCacheState::default()),
    };
    let _owned_log = DiskObservationLog {
        inner: Mutex::new(RecordedObservations::default()),
    };
    let _owned_shards = MaxScanShards {
        queue: Mutex::new(VecDeque::new()),
    };
    let _owned_giants = MaxConcurrentGiantFiles {
        state: Mutex::new(GiantGateState::default()),
        ready: Condvar::new(),
        deferred: AtomicUsize::new(0_usize),
    };
    const {
        assert!(MAX_SCAN_SHARDS >= 1_usize);
        assert!(MAX_CONCURRENT_GIANT_FILES >= 1_usize);
    }
    let mut cache = SessionCacheState::default();
    for ordinal in 0_usize..SESSION_CACHE {
        let progs = empty_programs();
        let reqs = Arc::new(ScreenRequirements::for_programs(&progs));
        service::test_session_state_put(&mut cache, key_for(ordinal), progs, reqs);
    }
    assert!(
        service::test_session_state_get(&mut cache, key_for(0_usize)).is_some(),
        "hot key 0 must be found and promoted to MRU"
    );
    let extra = empty_programs();
    let extra_reqs = Arc::new(ScreenRequirements::for_programs(&extra));
    service::test_session_state_put(&mut cache, key_for(SESSION_CACHE), extra, extra_reqs);

    assert_eq!(
        cache.entries.len(),
        SESSION_CACHE,
        "SessionCacheState must never grow beyond SESSION_CACHE entries"
    );
    assert!(
        service::test_session_state_get(&mut cache, key_for(0_usize)).is_some(),
        "recently accessed key 0 must survive LRU eviction"
    );
    assert!(
        service::test_session_state_get(&mut cache, key_for(1_usize)).is_none(),
        "least-recently-used key 1 must be evicted once SESSION_CACHE is exceeded"
    );
    assert!(
        service::test_session_state_get(&mut cache, key_for(SESSION_CACHE)).is_some(),
        "most recent entry must remain resident"
    );

    let obs_log = RecordedObservations::default();
    assert!(obs_log.entries.is_empty());
    const {
        assert!(DISK_OBSERVATION_LOG >= 1_024_usize);
    }
}

#[test]
fn session_cache_replaces_existing_key_without_growing() {
    let mut cache = SessionCacheState::default();
    let key = key_for(7_usize);
    let p1 = empty_programs();
    let r1 = Arc::new(ScreenRequirements::for_programs(&p1));
    let p2 = empty_programs();
    let r2 = Arc::new(ScreenRequirements::for_programs(&p2));
    service::test_session_state_put(&mut cache, key, p1, r1);
    service::test_session_state_put(&mut cache, key, p2, r2);
    assert_eq!(
        cache.entries.len(),
        1_usize,
        "reinserting an existing key must refresh in place without duplicating"
    );
    assert!(
        service::test_session_state_get(&mut cache, key).is_some(),
        "refreshed key must remain readable"
    );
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
        PipelineError::ObservationBindings {
            reason: Message::from("bad binding"),
        },
        PipelineError::PathNotText {
            path: PathBuf::from("/non-utf8"),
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
            | PipelineError::ObservationBindings { .. }
            | PipelineError::PathNotText { .. }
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
struct MatrixScan<P, H> {
    project: PhantomData<fn() -> (P, H)>,
    instruments: Recorder,
    scans: Arc<AtomicUsize>,
    action: MatrixScanAction,
}

#[derive(Clone, Debug)]
enum MatrixScanAction {
    Deliver,
    Observe(String),
    ObserveThenCreate { path: String, disk_file: PathBuf },
    FailAfterRows(BTreeMap<String, ScanError>),
}

struct MatrixScanPrep;

impl<'a, 'p, P, H, W> From<(&'a MatrixScan<P, H>, &'p [H], &'p [W], &'p W)> for MatrixScanPrep {
    fn from(_: (&'a MatrixScan<P, H>, &'p [H], &'p [W], &'p W)) -> Self {
        Self
    }
}

impl<'p> ScanPreparationServicePort<'p> for MatrixScanPrep {
    type Shared = ();
    fn share(self, _inputs: ScanInputs<'p>) -> Self::Shared {}
}

struct MatrixScanSession<'a, P, H, O> {
    scan: &'a MatrixScan<P, H>,
    observe: &'a O,
}

impl<'a, P, H, O, X>
    From<(
        &'a MatrixScan<P, H>,
        &'a [P],
        &'a O,
        &'a mut X,
        &'a mut MatrixScratch,
    )> for MatrixScanSession<'a, P, H, O>
{
    fn from(
        (scan, _projects, observe, _cross_file, _scratch): (
            &'a MatrixScan<P, H>,
            &'a [P],
            &'a O,
            &'a mut X,
            &'a mut MatrixScratch,
        ),
    ) -> Self {
        Self { scan, observe }
    }
}

impl<P: ProjectTablesServicePort<Recorder>, H: HostTablesServicePort, O: FileProject>
    ScanSessionServicePort<FakeAnswers> for MatrixScanSession<'_, P, H, O>
{
    fn scan(self, file: ScanFile<'_>, findings: &mut FileAnswers<FakeAnswers>) -> ScanResult {
        let _prev = self.scan.scans.fetch_add(1_usize, Ordering::SeqCst);
        match &self.scan.action {
            MatrixScanAction::Observe(extra) => {
                let _obs = self.observe.entry(Path::new(extra));
            }
            MatrixScanAction::ObserveThenCreate { path, disk_file } => {
                let _obs = self.observe.entry(Path::new(path));
                fs::write(disk_file, b"created mid-slot\n").expect("create extra file mid-slot");
            }
            MatrixScanAction::Deliver | MatrixScanAction::FailAfterRows(_) => {}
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
                    words: AnswerWords::default(),
                    partial: Vec::new(),
                },
            });
        }
        let status = if let MatrixScanAction::FailAfterRows(failures) = &self.scan.action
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

impl<P: ProjectTablesServicePort<Recorder>, H: HostTablesServicePort> ScanWorkers
    for MatrixScan<P, H>
{
    type Instruments = Recorder;
    type Store = FakeStore;
    type Host = H;
    type Project = P;
    type Shared<'p> = ();
    type Scratch<'s>
        = MatrixScratch
    where
        Self: 's;
    type Preparation<'a, 'p, W>
        = MatrixScanPrep
    where
        Self: 'a,
        Self::Host: 'p,
        W: SourceWordsServicePort + 'p;

    fn open<'s, 'p>(
        &'s self,
        _shared: &'s Self::Shared<'p>,
        _share: WorkerShare,
        _rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        'p: 's,
    {
        MatrixScratch
    }
}

impl<P: ProjectTablesServicePort<Recorder>, H: HostTablesServicePort> ScanServicePort
    for MatrixScan<P, H>
{
    type Session<'a, 's, O, X>
        = MatrixScanSession<'a, P, H, O>
    where
        Self: 's,
        's: 'a,
        O: FileProject + 'a,
        X: CrossFileSink<Self::Store, Self::Instruments> + 'a,
        Self::Project: 'a;

    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }
}

#[derive(Clone, Copy, Default)]
struct MatrixLanguage;

impl LanguagePort for MatrixLanguage {
    type Walk = EmptyWalk;
    type Project = EmptyLinkedProject;
    type Instruments = Recorder;
    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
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
        _s: &mut Symbols,
        _r: &mut ProjectFileRows,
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

/// Bind the population and handover worker to the selected tree lookup.
fn matrix_cross_file(
    rec: Recorder,
) -> MatrixCrossFile<
    impl CrossFileServicePort<Instruments = Recorder, Stores = FakeStore, Store = FakeStore>,
> {
    let backend = engine::cross_file(
        Arc::new(FakeStore),
        Arc::new(MatrixLanguage),
        MatrixMissing,
        engine::budget(rec.clone()),
        engine::serial_spread(rec.clone()),
        rec,
    );
    MatrixCrossFile { backend }
}

struct MatrixProjectSession<'a, Backend, O> {
    backend: &'a Backend,
    observe: &'a O,
}

impl<'a, Backend, O> From<(&'a MatrixCrossFile<Backend>, &'a O)>
    for MatrixProjectSession<'a, Backend, O>
{
    fn from((cf, observe): (&'a MatrixCrossFile<Backend>, &'a O)) -> Self {
        Self {
            backend: &cf.backend,
            observe,
        }
    }
}

impl<'a, Backend, O> ProjectSessionServicePort<Backend::Population>
    for MatrixProjectSession<'a, Backend, O>
where
    Backend: CrossFileServicePort<Instruments = Recorder, Stores = FakeStore, Store = FakeStore>,
    O: FileProject + 'a,
{
    fn project_population(
        self,
        _programs: &Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_>,
    ) -> Backend::Population {
        Backend::Project::from((self.backend, self.observe)).project_population(
            &empty_programs(),
            &[],
            inputs,
        )
    }
}

struct MatrixCrossFileSession;

impl<'a, Backend, H, O> From<(&'a MatrixCrossFile<Backend>, CrossFileRun<'a, H, O>)>
    for MatrixCrossFileSession
{
    fn from(_: (&'a MatrixCrossFile<Backend>, CrossFileRun<'a, H, O>)) -> Self {
        Self
    }
}

impl CrossFileSessionServicePort<FakeStore> for MatrixCrossFileSession {
    fn cross_file(
        self,
        _handovers: Handovers<FakeStore>,
        _ret: &mut ClosedPopulations<FakeAnswers>,
    ) -> Result<CrossFileAnswers<FakeAnswers>, CrossFileError> {
        Ok(CrossFileAnswers {
            rules: Vec::new(),
            unread: Box::new([]),
            dependencies: Vec::new(),
        })
    }
}

impl<Backend> CrossFileServicePort for MatrixCrossFile<Backend>
where
    Backend: CrossFileServicePort<Instruments = Recorder, Stores = FakeStore, Store = FakeStore>,
{
    type Population = Backend::Population;
    type Stores = FakeStore;
    type Dictionaries = Backend::Dictionaries;
    type Store = FakeStore;
    type Instruments = Recorder;
    type Project<'a, O>
        = MatrixProjectSession<'a, Backend, O>
    where
        Self: 'a,
        O: FileProject + 'a;
    type Session<'a, H, O>
        = MatrixCrossFileSession
    where
        Self: 'a,
        H: HostTablesServicePort + 'a,
        O: FileProject + CrossFileSource + 'a;

    fn handover(
        &self,
        prefix: &FrozenDictionary,
        absent: AbsentWord,
        vocabularies: &[TransferVocabulary<'_>],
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
}

#[derive(Clone, Default)]
struct MatrixLoad {
    calls: Arc<AtomicUsize>,
    second_rule_project_only: bool,
}

fn load_matrix_group(
    group: &LoadGroup<'_>,
    lower: &impl LowerServicePort,
    prepare: &impl Prepare,
    second_rule_project_only: bool,
) -> LoadedRules {
    let dict_service = catalog::dictionaries(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let _empty = dict_service.intern(&mut dict, TextBytes::from(&[][..]));
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&[][..]));
    let mut planned = Vec::new();
    for pack in group.packs {
        for rule in pack.rules {
            let cut = if second_rule_project_only && rule.ordinal == RuleOrdinal::from(1_u32) {
                RuleCut::ProjectOnly
            } else {
                RuleCut::FileLocal
            };
            planned.push(PlannedRule {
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
            let graph = lower.logical(&plan, &worker);
            let inputs = LogicalInputs::from(&graph);
            let logical = lower.program(&inputs);
            let prepared = prepare
                .prepare(&logical, &[], &mut dict)
                .expect("prepare ok");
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
        programs: Programs::from(ProgramParts {
            symbols: dict_service.freeze(dict),
            absent,
            catalogs: vec![plan],
            rules: entries,
        }),
        refused: Vec::new(),
    }
}

impl LoadOutboundPort for MatrixLoad {
    fn load(&self, groups: LoadGroups<'_>) -> LoadedRuleGroups {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let rec = Recorder::default();
        let lower = plan::lower(rec.clone());
        let prepare = plan::prepare(catalog::dictionaries(rec.clone()), rec);
        LoadedRuleGroups(
            groups
                .groups
                .iter()
                .map(|group| {
                    load_matrix_group(group, &lower, &prepare, self.second_rule_project_only)
                })
                .collect(),
        )
    }
}

/// Shared session-report wrapper so tests can inspect the report buffer after execution.
#[derive(Clone)]
struct SharedReport<R>(Arc<R>);

impl<R: SessionReportOutboundPort> SessionReportOutboundPort for SharedReport<R> {
    fn round(&self, tally: &RoundTally) {
        self.0.round(tally);
    }

    fn report(&self) -> FormattedSessionReport {
        self.0.report()
    }
}

/// Builds an uncached `LoadOutboundPort` around `loader`.
fn uncached_load<L, I>(loader: L, instruments: I) -> impl LoadOutboundPort
where
    L: LoadServicePort + Send + Sync,
    I: Instruments,
{
    programs_load::new(
        move |req| loader.load(req),
        PackCachePolicy::Disabled,
        |_, _| PackKeyBytes(Vec::new()),
        |_, _, _| Err(LoadPackFault::InvalidPayload),
        |_, _, _| Err(LoadPackFault::InvalidPayload),
        instruments,
    )
}

/// Collaborator ports and engine services owned by one pipeline session.
struct PipelineParts<Cf, Sc, Lg, Ld, Pg, Co, Ca, Sr, Rf, Sh> {
    /// Per-file scan engine.
    scan: Sc,
    /// Cross-file evaluation engine.
    cross_file: Cf,
    /// Linked languages port.
    language: Lg,
    /// Compatible-group rule loader.
    load: Ld,
    /// Repository file corpus.
    corpus: Co,
    /// Path glob matcher.
    path_globs: Pg,
    /// Cross-run cache port.
    cache: Ca,
    /// Per-round tally reporter.
    session_report: Sr,
    /// Refused-query attribution port.
    refusal: Rf,
    /// Worker scheduler.
    scheduler: Sh,
}

/// Builds a `BatchServicePort` wired to all Q1 domain services with the supplied `route` service.
fn test_pipeline<Cf, Sc, Lg, Ld, Co, Pg, Ca, Sr, Rf, Sh, Rt, I>(
    route: Rt,
    parts: PipelineParts<Cf, Sc, Lg, Ld, Pg, Co, Ca, Sr, Rf, Sh>,
    keeping: RowKeeping,
    policy: UnclaimedPolicy,
    instruments: I,
) -> impl BatchServicePort
where
    I: Instruments,
    Cf: CrossFileServicePort<Instruments = I>,
    Sc: ScanServicePort<
            Instruments = I,
            Store = Cf::Store,
            Host = Rt::Host,
            Project = Cf::Population,
        >,
    Lg: LanguagePort<Instruments = I>,
    Ld: LoadOutboundPort,
    Co: CorpusOutboundPort,
    Pg: PathGlobsOutboundPort,
    Ca: CacheOutboundPort,
    Sr: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    Sh: SchedulerOutboundPort,
    Rt: RouteServicePort,
{
    let cat = catalog::catalog(instruments.clone());
    let admit = admit_factory::new(instruments.clone());
    let answer_codec = answer_codec_factory::new(instruments.clone());
    let key_inputs = key_inputs_factory::new(
        answer_codec_factory::new(instruments.clone()),
        instruments.clone(),
    );
    let batch_decode = batch_decode_factory::new(
        decode_factory::new(
            ryo_engine::answers::factory::new(instruments.clone()),
            instruments.clone(),
        ),
        instruments.clone(),
    );
    let engine_plan = engine_plan_factory::new(
        catalog::catalog(instruments.clone()),
        catalog::description(instruments.clone()),
        admit_factory::new(instruments.clone()),
        route_factory::new(instruments.clone()),
        instruments.clone(),
    );
    let catalog_snapshot = ryo_engine::scan::concepts::catalog_snapshot::factory::new(
        catalog::catalog(instruments.clone()),
        instruments.clone(),
    )
    .capture();
    let answer_codec = Arc::new(answer_codec);
    let domain = PipelineDomain {
        admission: ScopeAdmission {
            admit,
            keys: ScopeKeys {
                answer_codec: Arc::clone(&answer_codec),
                key_inputs,
            },
        },
        planning: Planning {
            routing: PipelineRouting { route, engine_plan },
            answers: PipelineAnswers {
                catalog: cat,
                batch_decode,
                catalog_snapshot,
            },
        },
    };
    let core = CorePipelineParts {
        engines: Engines {
            scan: parts.scan,
            cross_file: parts.cross_file,
        },
        rules: RuleSelection {
            language: parts.language,
            loading: Loading {
                load: parts.load,
                path_globs: parts.path_globs,
            },
        },
    };
    let corpus = Arc::new(SelectedCorpus::<Co, Co>::Memory(parts.corpus));
    let observer_host =
        slot_observer_factory::new(Arc::clone(&corpus), answer_codec, instruments.clone());
    let storage = SelectedStorage {
        inventory: Inventory {
            corpus,
            observer_host,
        },
        cache: SelectedCache::<Ca, Ca, Ca>::Discard(parts.cache),
    };
    let runtime = SelectedRuntime {
        reporting: Reporting {
            session_report: SelectedSessionReport::<Sr, Sr, Sr>::Off(parts.session_report),
            refusal: SelectedRefusal::<Rf, fn(&RyoQlQuery, &[HostedRelation]) -> Refusal>::Port(
                parts.refusal,
            ),
        },
        scheduler: SelectedScheduler::<Arc<Sh>, Arc<Sh>>::Sequential(Arc::new(parts.scheduler)),
    };
    super::factory::new(core, storage, runtime, domain, keeping, policy, instruments)
}

#[derive(Clone)]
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
    fn observe_entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }
    fn consulted_ancestor(&self, _path: &FilePath) -> ConsultedAncestor {
        ConsultedAncestor::Unverifiable
    }
    fn for_root(&self, _root: RequestRoot) -> Self {
        self.clone()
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
    let rec = Recorder::default();
    let route = route_factory::new(rec.clone());
    let cache = CacheFake::new();
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let parts = PipelineParts {
        scan: MatrixScan {
            project: PhantomData,
            instruments: rec.clone(),
            scans: Arc::clone(&scans),
            action: MatrixScanAction::Deliver,
        },
        cross_file: matrix_cross_file(rec.clone()),
        language: MatrixLanguage,
        load: MatrixLoad::default(),
        corpus: CorpusFake::from_files(Vec::new()),
        path_globs: globset_globs::new(rec.clone()),
        cache: cache.clone(),
        session_report: SessionReportFake::default(),
        refusal: RefusalFake::unspanned(),
        scheduler: rayon_scheduler::new(WorkersAsked::from(2_u32), rec.clone()),
    };
    check(
        &test_pipeline(
            route,
            parts,
            RowKeeping::OnePerKey,
            UnclaimedPolicy::Ignore,
            rec,
        ),
        &cache,
        &scans,
    );
}

fn check(service: &impl BatchServicePort, cache: &CacheFake, scans: &AtomicUsize) {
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
    let length = Slot::Value(DecodedCell::Number(CellNumber::from(5_i64)));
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
        Ok(PipelineReport {
            decoded: DecodedAnswer {
                rows: vec![row],
                ..DecodedAnswer::default()
            },
            ..PipelineReport::default()
        }),
        Err(PipelineError::DuplicateHostRelation {
            name: HostRelationName::from("meta".to_owned()),
        }),
    ];
    let run_checked = |gate: fn() -> Result<(), &'static str>| {
        fn call<P, G, E2>(
            service: &P,
            requests: Vec<CorpusQueryRequest>,
            gate: G,
        ) -> CheckedBatchResult<PipelineError, E2>
        where
            P: BatchServicePort,
            G: FnOnce() -> Result<(), E2> + Send,
            E2: Send,
        {
            P::Checked::from((service, gate)).execute_checked(CorpusQueryRequests(requests))
        }
        call(service, requests.clone(), gate)
    };
    assert_eq!(run_checked(|| Err("denied")).results, expected);
    assert_eq!(scans.load(Ordering::SeqCst), 1);
    assert_eq!(cache.keep_calls(), 0);
    assert_eq!(cache.read().expect("denied cache").scopes, Vec::new());
    assert_eq!(run_checked(|| Err("denied")).publish_gate, Err("denied"));
    assert_eq!(scans.load(Ordering::SeqCst), 2, "denial forces a rescan");
    assert_eq!(cache.keep_calls(), 0);
    assert_eq!(cache.read().expect("second denial").scopes, Vec::new());
    assert_eq!(run_checked(|| Ok(())).publish_gate, Ok(()));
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
        row_keeping: None,
        unclaimed: None,
    }
}

fn run_invalidation_pair(first: CorpusQueryRequest, second: CorpusQueryRequest) -> (usize, usize) {
    let cache = CacheFake::new();
    let make_svc = |shared_cache: CacheFake| {
        let rec = Recorder::default();
        let scans = Arc::new(AtomicUsize::new(0_usize));
        let loads = Arc::new(AtomicUsize::new(0_usize));
        let svc = test_pipeline(
            route_factory::new((rec).clone()),
            PipelineParts {
                scan: MatrixScan {
                    project: PhantomData,
                    instruments: rec.clone(),
                    scans: Arc::clone(&scans),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: matrix_cross_file(rec.clone()),
                language: MatrixLanguage,
                load: MatrixLoad {
                    calls: Arc::clone(&loads),
                    second_rule_project_only: false,
                },
                corpus: CorpusFake::from_files(vec![CorpusFile {
                    executable: FileExecutable::PosixNotExecutable,
                    path: FilePath::from("a.txt".to_owned()),
                    bytes: OwnedFileBytes::from(b"hello".as_slice()),
                }]),
                path_globs: globset_globs::new(rec.clone()),
                cache: shared_cache,
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            },
            RowKeeping::OnePerKey,
            UnclaimedPolicy::Ignore,
            rec,
        );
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
    let svc = test_pipeline(
        route_factory::new((rec).clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: matrix_cross_file(rec.clone()),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: globset_globs::new(rec.clone()),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec,
    );
    let rep = svc
        .execute(vec![beside_req])
        .remove(0_usize)
        .expect("beside ok");
    let nums: Vec<i64> = rep
        .decoded
        .rows
        .iter()
        .filter_map(|row| match row.subject {
            Slot::Value(DecodedCell::Number(num)) => Some(i64::from(num)),
            Slot::Value(
                DecodedCell::File(_)
                | DecodedCell::Node(_)
                | DecodedCell::Span(_)
                | DecodedCell::Symbol(_)
                | DecodedCell::Flag(_),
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
        let svc = test_pipeline(
            route_factory::new((rec).clone()),
            PipelineParts {
                scan: MatrixScan {
                    project: PhantomData,
                    instruments: rec.clone(),
                    scans: Arc::clone(&scans),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: matrix_cross_file(rec.clone()),
                language: MatrixLanguage,
                load: MatrixLoad::default(),
                corpus: ScriptedCorpus {
                    include_walk_unread: inc,
                    unstable_reads: unstable,
                },
                path_globs: globset_globs::new(rec.clone()),
                cache: shared_cache,
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            },
            RowKeeping::OnePerKey,
            UnclaimedPolicy::Ignore,
            rec,
        );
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
        let svc = test_pipeline(
            route_factory::new((rec).clone()),
            PipelineParts {
                scan: MatrixScan {
                    project: PhantomData,
                    instruments: rec.clone(),
                    scans: Arc::clone(&scans),
                    action: MatrixScanAction::Observe("outside.txt".to_owned()),
                },
                cross_file: matrix_cross_file(rec.clone()),
                language: MatrixLanguage,
                load: MatrixLoad::default(),
                corpus: ignore_corpus::new(root, Vec::new(), SkippedDirs::default(), rec.clone()),
                path_globs: globset_globs::new(rec.clone()),
                cache: shared_cache,
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            },
            RowKeeping::OnePerKey,
            UnclaimedPolicy::Ignore,
            rec,
        );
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
    let report_adapter = Arc::new(check_session_report::new(rec.clone()));
    let failing_keep = CacheFake::failing_keep(CacheError::Unwritable {
        directory: CacheDirectory::from(PathBuf::from("/readonly")),
        reason: CacheFailure::from("disk full"),
    });
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: matrix_cross_file(rec.clone()),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: PathGlobsFake,
            cache: failing_keep,
            session_report: SharedReport(Arc::clone(&report_adapter)),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec.clone(),
    );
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
    let formatted =
        Option::<SessionReportText>::from(report_adapter.report()).expect("session report text");
    assert!(
        formatted.as_ref().contains("disk full"),
        "M4 keep failure reason surfaced in session report"
    );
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
        row_keeping: None,
        unclaimed: None,
    }
}

#[test]
fn project_only_filesystem_file_query_returns_exact_paths_through_pipeline() {
    let repo_dir = TempDir::new().expect("repo dir");
    fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    fs::write(repo_dir.path().join("README.md"), "# readme\n").expect("write README.md");
    fs::write(repo_dir.path().join("src/lib.ext"), "fn_alpha\n").expect("write lib.ext");
    fs::write(repo_dir.path().join("src/util.ext"), "fn_beta\n").expect("write util.ext");

    let query = RyoQlQuery::try_from(QueryView::from(
        "let files = select path from \"filesystem.file\";\nemit files subject path key(path);",
    ))
    .expect("project-only query parses");

    let svc = test_pipeline(
        route_factory::new(Off),
        PipelineParts {
            scan: full_stack::build_scan_service(),
            cross_file: full_stack::build_cross_file_service(),
            language: full_stack::ext_language_port(),
            load: uncached_load(FullProgramsLoad, Off),
            corpus: ignore_corpus::new(
                RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
                Vec::new(),
                SkippedDirs::default(),
                Off,
            ),
            path_globs: globset_globs::new(Off),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(2_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        Off,
    );
    let report = svc
        .execute(vec![full_disk_request(repo_dir.path(), "all_files", query)])
        .remove(0_usize)
        .expect("PipelineService must evaluate ProjectOnly filesystem.file with 0 errors");
    assert!(report.decoded.unknowns.is_empty(), "0 unknowns expected");
    assert!(report.decoded.skipped.is_empty(), "0 skipped expected");
    let mut paths: Vec<String> = report
        .decoded
        .rows
        .iter()
        .map(|row| {
            let Slot::Value(DecodedCell::File(path)) = &row.subject else {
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
    let repo_dir = TempDir::new().expect("repo dir");
    fs::create_dir_all(repo_dir.path().join("src")).expect("create src");
    fs::write(repo_dir.path().join("README.md"), "# docs\nnot ext code\n")
        .expect("write README.md");
    fs::write(repo_dir.path().join("src/lib.ext"), "fn_alpha fn_beta\n").expect("write lib.ext");

    let query = RyoQlQuery::try_from(QueryView::from(
        "let funcs = select * from \"function\";\nemit funcs subject file key(span);",
    ))
    .expect("function query parses");

    let svc = test_pipeline(
        route_factory::new(Off),
        PipelineParts {
            scan: full_stack::build_scan_service(),
            cross_file: full_stack::build_cross_file_service(),
            language: full_stack::ext_language_port(),
            load: uncached_load(FullProgramsLoad, Off),
            corpus: ignore_corpus::new(
                RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
                Vec::new(),
                SkippedDirs::default(),
                Off,
            ),
            path_globs: globset_globs::new(Off),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(2_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        Off,
    );
    let report = svc
        .execute(vec![full_disk_request(
            repo_dir.path(),
            "all_functions",
            query,
        )])
        .remove(0_usize)
        .expect("mixed claimed/unclaimed repo must succeed with 0 errors");
    assert!(report.decoded.unknowns.is_empty(), "0 unknowns expected");
    assert!(report.decoded.skipped.is_empty(), "0 skipped expected");
    assert_eq!(report.decoded.rows.len(), 2_usize);
    let mut names: Vec<String> = report
        .decoded
        .rows
        .iter()
        .map(|row| {
            let Slot::Value(DecodedCell::File(path)) = &row.subject else {
                panic!("expected File subject cell, got {:?}", row.subject);
            };
            assert_eq!(path.as_ref(), "src/lib.ext");
            row.columns
                .iter()
                .find(|col| col.name.as_ref() == "name")
                .map(|col| {
                    let Slot::Value(DecodedCell::Symbol(sym)) = &col.value else {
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
struct SharedRoundRecorder(Arc<Mutex<Vec<RoundTally>>>);

impl SessionReportOutboundPort for SharedRoundRecorder {
    fn round(&self, tally: &RoundTally) {
        self.0
            .lock()
            .expect("round recorder lock")
            .push(tally.clone());
    }

    fn report(&self) -> FormattedSessionReport {
        FormattedSessionReport::Silent
    }
}

/// Spy wrapping any `Scan` service to record every `ScanWorkers::open` call's `WorkerShare`.
struct RecordingScan<S> {
    inner: S,
    open_shares: Arc<Mutex<Vec<usize>>>,
}

struct RecordingScanPrep<'a, 'p, S: ScanWorkers + 'a, W: SourceWordsServicePort + 'p>
where
    S::Host: 'p,
{
    inner: S::Preparation<'a, 'p, W>,
}

impl<'a, 'p, S: ScanWorkers + 'a, W: SourceWordsServicePort + 'p>
    From<(&'a RecordingScan<S>, &'p [S::Host], &'p [W], &'p W)> for RecordingScanPrep<'a, 'p, S, W>
where
    S::Host: 'p,
{
    fn from(
        (scan, hosts, lang_words, fallback): (&'a RecordingScan<S>, &'p [S::Host], &'p [W], &'p W),
    ) -> Self {
        Self {
            inner: S::Preparation::from((&scan.inner, hosts, lang_words, fallback)),
        }
    }
}

impl<'a, 'p, S: ScanWorkers + 'a, W: SourceWordsServicePort + 'p> ScanPreparationServicePort<'p>
    for RecordingScanPrep<'a, 'p, S, W>
where
    S::Host: 'p,
{
    type Shared = S::Shared<'p>;

    fn share(self, inputs: ScanInputs<'p>) -> Self::Shared {
        self.inner.share(inputs)
    }
}

struct RecordingScanSession<'a, 's, S, O, X>
where
    S: ScanServicePort + 's,
    's: 'a,
    O: FileProject + 'a,
    X: CrossFileSink<S::Store, S::Instruments> + 'a,
    S::Project: 'a,
{
    inner: S::Session<'a, 's, O, X>,
}

impl<'a, 's, S, O, X>
    From<(
        &'a RecordingScan<S>,
        &'a [S::Project],
        &'a O,
        &'a mut X,
        &'a mut S::Scratch<'s>,
    )> for RecordingScanSession<'a, 's, S, O, X>
where
    S: ScanServicePort + 's,
    's: 'a,
    O: FileProject + 'a,
    X: CrossFileSink<S::Store, S::Instruments> + 'a,
    S::Project: 'a,
{
    fn from(
        (scan, projects, observe, cross_file, scratch): (
            &'a RecordingScan<S>,
            &'a [S::Project],
            &'a O,
            &'a mut X,
            &'a mut S::Scratch<'s>,
        ),
    ) -> Self {
        Self {
            inner: S::Session::from((&scan.inner, projects, observe, cross_file, scratch)),
        }
    }
}

impl<'a, 's, S, O, X> ScanSessionServicePort<<S::Store as WorkerTablesServicePort>::Answers>
    for RecordingScanSession<'a, 's, S, O, X>
where
    S: ScanServicePort + 's,
    's: 'a,
    O: FileProject + 'a,
    X: CrossFileSink<S::Store, S::Instruments> + 'a,
    S::Project: 'a,
{
    fn scan(
        self,
        file: ScanFile<'_>,
        findings: &mut FileAnswers<<S::Store as WorkerTablesServicePort>::Answers>,
    ) -> ScanResult {
        self.inner.scan(file, findings)
    }
}

impl<S: ScanWorkers> ScanWorkers for RecordingScan<S> {
    type Instruments = S::Instruments;
    type Store = S::Store;
    type Host = S::Host;
    type Project = S::Project;
    type Shared<'p> = S::Shared<'p>;
    type Scratch<'s>
        = S::Scratch<'s>
    where
        Self: 's;
    type Preparation<'a, 'p, W>
        = RecordingScanPrep<'a, 'p, S, W>
    where
        Self: 'a,
        Self::Host: 'p,
        W: SourceWordsServicePort + 'p;

    fn open<'s, 'p>(
        &'s self,
        shared: &'s Self::Shared<'p>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        'p: 's,
    {
        self.open_shares
            .lock()
            .expect("open_shares lock")
            .push(usize::from(share.0));
        self.inner.open(shared, share, rules)
    }
}

impl<S: ScanServicePort> ScanServicePort for RecordingScan<S> {
    type Session<'a, 's, O, X>
        = RecordingScanSession<'a, 's, S, O, X>
    where
        Self: 's,
        's: 'a,
        O: FileProject + 'a,
        X: CrossFileSink<Self::Store, Self::Instruments> + 'a,
        Self::Project: 'a;

    fn instruments(&self) -> &Self::Instruments {
        self.inner.instruments()
    }
}

#[test]
fn pipeline_caches_screen_requirements_propagates_round_tally_and_reuses_worker_scratch() {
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

    let open_shares = Arc::new(Mutex::new(Vec::new()));
    let rounds = SharedRoundRecorder::default();
    let svc = test_pipeline(
        route_factory::new(Off),
        PipelineParts {
            scan: RecordingScan {
                inner: full_stack::build_scan_service(),
                open_shares: Arc::clone(&open_shares),
            },
            cross_file: full_stack::build_cross_file_service(),
            language: full_stack::ext_language_port(),
            load: uncached_load(FullProgramsLoad, Off),
            corpus: ignore_corpus::new(
                RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
                Vec::new(),
                SkippedDirs::default(),
                Off,
            ),
            path_globs: globset_globs::new(Off),
            cache: CacheFake::new(),
            session_report: rounds.clone(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(2_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        Off,
    );

    let first = svc
        .execute(vec![full_disk_request(
            repo_dir.path(),
            "all_functions",
            query.clone(),
        )])
        .remove(0_usize)
        .expect("first run succeeds");
    assert_eq!(first.decoded.rows.len(), 12_usize);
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
    assert_eq!(second.decoded.rows.len(), 12_usize);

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
    let mut report = PipelineReport {
        unread: vec![Unread {
            path: FilePath::from("z.txt".to_owned()),
            reason: ReadFailure::from("unreadable".to_owned()),
        }],
        ..PipelineReport::default()
    };
    service::test_merge_walk_unread(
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
    let repo_dir = TempDir::new().expect("tempdir");
    fs::write(repo_dir.path().join("notes.txt"), "plain text\n").expect("write unclaimed");

    let build_pipeline = |policy: UnclaimedPolicy| {
        let parts = PipelineParts {
            scan: RecordingScan {
                inner: full_stack::build_scan_service(),
                open_shares: Arc::new(Mutex::new(Vec::new())),
            },
            cross_file: full_stack::build_cross_file_service(),
            language: full_stack::ext_language_port(),
            load: uncached_load(FullProgramsLoad, Off),
            corpus: ignore_corpus::new(
                RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
                Vec::new(),
                SkippedDirs::default(),
                Off,
            ),
            path_globs: globset_globs::new(Off),
            cache: CacheFake::new(),
            session_report: SharedRoundRecorder::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        };
        let keeping = match policy {
            UnclaimedPolicy::Ignore => RowKeeping::OnePerKey,
            UnclaimedPolicy::Report => RowKeeping::EveryRow,
        };
        test_pipeline(route_factory::new(Off), parts, keeping, policy, Off)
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
        row_keeping: None,
        unclaimed: None,
    };

    let svc = test_pipeline(
        route_factory::new(Off),
        PipelineParts {
            scan: full_stack::build_scan_service(),
            cross_file: full_stack::build_cross_file_service(),
            language: full_stack::ext_language_port(),
            load: uncached_load(FullProgramsLoad, Off),
            corpus: ignore_corpus::new(
                RootPath::from(repo_dir.path().to_string_lossy().into_owned()),
                Vec::new(),
                SkippedDirs::default(),
                Off,
            ),
            path_globs: globset_globs::new(Off),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(2_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        Off,
    );

    let report = svc
        .execute(vec![request])
        .remove(0_usize)
        .expect("split-cut rules with distinct include globs must execute cleanly");
    assert!(
        report.decoded.unknowns.is_empty(),
        "0 unknowns expected, got {:?}",
        report.decoded.unknowns
    );
    let mut hits: Vec<(String, String)> = report
        .decoded
        .rows
        .iter()
        .map(|row| {
            let Slot::Value(DecodedCell::File(path)) = &row.subject else {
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

#[derive(Clone)]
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

    fn observe_entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }

    fn consulted_ancestor(&self, _path: &FilePath) -> ConsultedAncestor {
        ConsultedAncestor::Unverifiable
    }

    fn for_root(&self, _root: RequestRoot) -> Self {
        self.clone()
    }
}

struct DiscardTestCache;

impl CacheOutboundPort for DiscardTestCache {
    fn persistence(&self) -> CachePersistence {
        CachePersistence::Discard
    }

    fn read(&self) -> Result<Kept, CacheError> {
        Ok(Kept::default())
    }

    fn keep(&self, _updates: &Kept) -> Result<(), CacheError> {
        Ok(())
    }

    fn build_identity(&self) -> Result<BuildIdentityLookup, CacheError> {
        Ok(BuildIdentityLookup::Absent)
    }
}

#[test]
fn on_disk_worker_unstable_read_surfaces_unread_and_skips_cache_publish() {
    let mut disk_req = matrix_request(Vec::new());
    disk_req.corpus = Corpus::Disk(CorpusListing::Walked);

    // CachePersistence::Discard: zero upfront reads, worker reads once (call 0) and surfaces Unstable as unread.
    let discard_reads = Arc::new(AtomicUsize::new(0_usize));
    let discard_rec = Recorder::default();
    let discard_svc = test_pipeline(
        route_factory::new((discard_rec).clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: discard_rec.clone(),
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: matrix_cross_file(discard_rec.clone()),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: SecondReadUnstableCorpus {
                reads: Arc::clone(&discard_reads),
                fail_on_call: 0_usize,
            },
            path_globs: globset_globs::new(discard_rec.clone()),
            cache: DiscardTestCache,
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        discard_rec,
    );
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
    let active_svc = test_pipeline(
        route_factory::new((active_rec).clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: active_rec.clone(),
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: matrix_cross_file(active_rec.clone()),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: SecondReadUnstableCorpus {
                reads: Arc::clone(&active_reads),
                fail_on_call: 0_usize,
            },
            path_globs: globset_globs::new(active_rec.clone()),
            cache: active_cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        active_rec,
    );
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
    LazyDeleted,
    LazySameSizeMutated,
}

fn synthetic_disk_origin() -> FileOrigin {
    scheduled_corpus::disk_origin(InodeNumber::from(42_u64), EditClock::StatusChange)
}

#[derive(Clone)]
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
        let identical_stamp = Stamp {
            origin: synthetic_disk_origin(),
            size: FileSize::from(4_u64),
            executable: FileExecutable::PosixNotExecutable,
        };
        if call >= 1_usize {
            return match self.mode {
                SecondReadDivergence::Deleted | SecondReadDivergence::LazyDeleted => {
                    Err(CorpusError::Missing {
                        path,
                        reason: ReadFailure::from("deleted after admission".to_owned()),
                    })
                }
                SecondReadDivergence::Mutated | SecondReadDivergence::LazySameSizeMutated => {
                    Ok(FileVersion {
                        bytes: OwnedFileBytes::from(&b"DIFF"[..]),
                        stamp: identical_stamp,
                    })
                }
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
            SecondReadDivergence::LazyDeleted | SecondReadDivergence::LazySameSizeMutated => {
                Ok(FileVersion {
                    bytes: OwnedFileBytes::from(&b"ORIG"[..]),
                    stamp: identical_stamp,
                })
            }
        }
    }

    fn root(&self) -> RootState {
        RootState::Usable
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

    fn observe_entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }

    fn consulted_ancestor(&self, _path: &FilePath) -> ConsultedAncestor {
        ConsultedAncestor::Unverifiable
    }

    fn for_root(&self, _root: RequestRoot) -> Self {
        self.clone()
    }
}

#[test]
fn on_disk_deleted_or_mutated_between_admission_and_scan_skips_cache_publish() {
    let mut disk_req = matrix_request(Vec::new());
    disk_req.corpus = Corpus::Disk(CorpusListing::Walked);

    for mode in [SecondReadDivergence::Deleted, SecondReadDivergence::Mutated] {
        let reads = Arc::new(AtomicUsize::new(0_usize));
        let cache = CacheFake::new();
        let rec = Recorder::default();
        let svc = test_pipeline(
            route_factory::new((rec).clone()),
            PipelineParts {
                scan: MatrixScan {
                    project: PhantomData,
                    instruments: rec.clone(),
                    scans: Arc::new(AtomicUsize::new(0_usize)),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: matrix_cross_file(rec.clone()),
                language: MatrixLanguage,
                load: MatrixLoad::default(),
                corpus: SecondReadDivergingCorpus {
                    reads: Arc::clone(&reads),
                    mode,
                },
                path_globs: globset_globs::new(rec.clone()),
                cache: cache.clone(),
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            },
            RowKeeping::OnePerKey,
            UnclaimedPolicy::Ignore,
            rec,
        );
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
        let svc = test_pipeline(
            route_factory::new((rec.clone()).clone()),
            PipelineParts {
                scan: MatrixScan {
                    project: PhantomData,
                    instruments: rec.clone(),
                    scans: Arc::clone(&scans),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: matrix_cross_file(rec.clone()),
                language: MatrixLanguage,
                load: MatrixLoad::default(),
                corpus: ignore_corpus::new(root, Vec::new(), SkippedDirs::default(), rec.clone()),
                path_globs: globset_globs::new(rec.clone()),
                cache,
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            },
            RowKeeping::OnePerKey,
            UnclaimedPolicy::Ignore,
            rec.clone(),
        );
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
    assert_eq!(cold_report.decoded.rows.len(), 1_usize);

    // Warm run: identical stat/stamp hits cache with 0 reads and 0 scans.
    let (warm_report, warm_scans, warm_reads) = run_once(shared_cache.clone());
    assert_eq!(warm_scans, 0_usize, "warm hit must skip worker scan");
    assert_eq!(warm_reads, 0_u64, "warm hit must not read disk file bytes");
    assert_eq!(warm_report.decoded.rows, cold_report.decoded.rows);

    // Edited file: stamp changes -> cache miss, reads file ONCE, updates report.
    fs::write(&file_path, b"hello updated world!\n").expect("update src.txt");
    let (edited_report, edited_scans, edited_reads) = run_once(shared_cache);
    assert_eq!(edited_scans, 1_usize, "edited file must invalidate cache");
    assert_eq!(
        edited_reads, 1_u64,
        "edited file miss must read exactly once"
    );
    assert_ne!(edited_report.decoded.rows, cold_report.decoded.rows);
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
        let svc = test_pipeline(
            route_factory::new((rec).clone()),
            PipelineParts {
                scan: MatrixScan {
                    project: PhantomData,
                    instruments: rec.clone(),
                    scans: Arc::clone(&scans),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: matrix_cross_file(rec.clone()),
                language: MatrixLanguage,
                load: MatrixLoad::default(),
                corpus: CorpusFake::from_files(vec![CorpusFile {
                    executable: FileExecutable::PosixNotExecutable,
                    path: FilePath::from("mem.txt".to_owned()),
                    bytes: OwnedFileBytes::from(body),
                }]),
                path_globs: globset_globs::new(rec.clone()),
                cache: given_cache.clone(),
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            },
            RowKeeping::OnePerKey,
            UnclaimedPolicy::Ignore,
            rec,
        );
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
    assert_eq!(given_same.decoded.rows, given_first.decoded.rows);
    let (given_diff, diff_scans) = run_given(b"HELLO");
    assert_eq!(
        diff_scans, 1_usize,
        "same-size different Given bytes must NOT collide in Active cache"
    );
    assert_eq!(given_diff.decoded.rows.len(), 1_usize);
}

type RecordedFileIds = Arc<Mutex<Vec<Vec<(FilePath, FileId)>>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecordedInventoryKind {
    Read,
    OnDisk,
    Absent,
    Unread,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RecordedInventoryEntry {
    path: FilePath,
    kind: RecordedInventoryKind,
}

#[derive(Clone, Default)]
struct ScriptedCrossFileState {
    observe_marker: Option<String>,
    lazy_read_path: Option<String>,
    lazy_read_outcomes: Arc<Mutex<Vec<ProjectSource>>>,
    emitted_dependencies: Arc<Mutex<Vec<RequestDependencies>>>,
    emitted_unread: Arc<Mutex<Vec<RequestUnread>>>,
    population_inventories: Arc<Mutex<Vec<Vec<FilePath>>>>,
    cross_file_inventories: RecordedFileIds,
    cross_file_subjects: RecordedFileIds,
    cross_file_inventory_entries: Arc<Mutex<Vec<Vec<RecordedInventoryEntry>>>>,
}

struct ScriptedCrossFile<Backend> {
    backend: Backend,
    state: ScriptedCrossFileState,
}

fn scripted_cross_file(
    rec: Recorder,
    state: ScriptedCrossFileState,
) -> ScriptedCrossFile<
    impl CrossFileServicePort<Instruments = Recorder, Stores = FakeStore, Store = FakeStore>,
> {
    let backend = engine::cross_file(
        Arc::new(FakeStore),
        Arc::new(MatrixLanguage),
        MatrixMissing,
        engine::budget(rec.clone()),
        engine::serial_spread(rec.clone()),
        rec,
    );
    ScriptedCrossFile { backend, state }
}

struct ScriptedProjectSession<'a, Backend, O> {
    backend: &'a Backend,
    observe: &'a O,
    state: &'a ScriptedCrossFileState,
}

impl<'a, Backend, O> From<(&'a ScriptedCrossFile<Backend>, &'a O)>
    for ScriptedProjectSession<'a, Backend, O>
{
    fn from((cf, observe): (&'a ScriptedCrossFile<Backend>, &'a O)) -> Self {
        Self {
            backend: &cf.backend,
            observe,
            state: &cf.state,
        }
    }
}

impl<'a, Backend, O> ProjectSessionServicePort<Backend::Population>
    for ScriptedProjectSession<'a, Backend, O>
where
    Backend: CrossFileServicePort<Instruments = Recorder, Stores = FakeStore, Store = FakeStore>,
    O: FileProject + 'a,
{
    fn project_population(
        self,
        _programs: &Programs,
        _selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_>,
    ) -> Backend::Population {
        self.state
            .population_inventories
            .lock()
            .expect("lock population_inventories")
            .push(inputs.inventory.to_vec());
        if let Some(marker) = &self.state.observe_marker {
            let _obs = self.observe.entry(Path::new(marker.as_str()));
        }
        Backend::Project::from((self.backend, self.observe)).project_population(
            &empty_programs(),
            &[],
            inputs,
        )
    }
}

struct ScriptedCrossFileSession<'a, H, O> {
    run: CrossFileRun<'a, H, O>,
    state: &'a ScriptedCrossFileState,
}

impl<'a, Backend, H, O> From<(&'a ScriptedCrossFile<Backend>, CrossFileRun<'a, H, O>)>
    for ScriptedCrossFileSession<'a, H, O>
{
    fn from((cf, run): (&'a ScriptedCrossFile<Backend>, CrossFileRun<'a, H, O>)) -> Self {
        Self {
            run,
            state: &cf.state,
        }
    }
}

impl<H: HostTablesServicePort, O: FileProject + CrossFileSource>
    CrossFileSessionServicePort<FakeStore> for ScriptedCrossFileSession<'_, H, O>
{
    fn cross_file(
        self,
        _handovers: Handovers<FakeStore>,
        _ret: &mut ClosedPopulations<FakeAnswers>,
    ) -> Result<CrossFileAnswers<FakeAnswers>, CrossFileError> {
        for req in self.run.requests {
            let inv: Vec<(FilePath, FileId)> = req
                .inventory_files
                .iter()
                .map(|file| match file {
                    RequestFile::Read { file, path, .. }
                    | RequestFile::OnDisk { file, path }
                    | RequestFile::Absent { file, path } => {
                        (FilePath::from(path.as_ref().to_owned()), *file)
                    }
                    RequestFile::Unread { file, refused } => (refused.path.clone(), *file),
                })
                .collect();
            self.state
                .cross_file_inventories
                .lock()
                .expect("lock cross_file_inventories")
                .push(inv);
            let entries: Vec<RecordedInventoryEntry> = req
                .inventory_files
                .iter()
                .map(|file| match file {
                    RequestFile::Read { path, .. } => RecordedInventoryEntry {
                        path: FilePath::from(path.as_ref().to_owned()),
                        kind: RecordedInventoryKind::Read,
                    },
                    RequestFile::OnDisk { path, .. } => RecordedInventoryEntry {
                        path: FilePath::from(path.as_ref().to_owned()),
                        kind: RecordedInventoryKind::OnDisk,
                    },
                    RequestFile::Absent { path, .. } => RecordedInventoryEntry {
                        path: FilePath::from(path.as_ref().to_owned()),
                        kind: RecordedInventoryKind::Absent,
                    },
                    RequestFile::Unread { refused, .. } => RecordedInventoryEntry {
                        path: refused.path.clone(),
                        kind: RecordedInventoryKind::Unread,
                    },
                })
                .collect();
            self.state
                .cross_file_inventory_entries
                .lock()
                .expect("lock cross_file_inventory_entries")
                .push(entries);
            let sub: Vec<(FilePath, FileId)> = req
                .files
                .iter()
                .map(|file| match file {
                    RequestFile::Read { file, path, .. }
                    | RequestFile::OnDisk { file, path }
                    | RequestFile::Absent { file, path } => {
                        (FilePath::from(path.as_ref().to_owned()), *file)
                    }
                    RequestFile::Unread { file, refused } => (refused.path.clone(), *file),
                })
                .collect();
            self.state
                .cross_file_subjects
                .lock()
                .expect("lock cross_file_subjects")
                .push(sub);
            if let Some(path) = &self.state.lazy_read_path {
                let got = req.observe.read_bytes(SourcePath::from(path.as_str()));
                self.state
                    .lazy_read_outcomes
                    .lock()
                    .expect("lock lazy_read_outcomes")
                    .push(got);
            }
        }
        let dependencies = self
            .state
            .emitted_dependencies
            .lock()
            .expect("lock emitted_dependencies")
            .clone();
        let unread = self
            .state
            .emitted_unread
            .lock()
            .expect("lock emitted_unread")
            .clone()
            .into_boxed_slice();
        Ok(CrossFileAnswers {
            rules: Vec::new(),
            unread,
            dependencies,
        })
    }
}

impl<Backend> CrossFileServicePort for ScriptedCrossFile<Backend>
where
    Backend: CrossFileServicePort<Instruments = Recorder, Stores = FakeStore, Store = FakeStore>,
{
    type Population = Backend::Population;
    type Stores = FakeStore;
    type Dictionaries = Backend::Dictionaries;
    type Store = FakeStore;
    type Instruments = Recorder;
    type Project<'a, O>
        = ScriptedProjectSession<'a, Backend, O>
    where
        Self: 'a,
        O: FileProject + 'a;
    type Session<'a, H, O>
        = ScriptedCrossFileSession<'a, H, O>
    where
        Self: 'a,
        H: HostTablesServicePort + 'a,
        O: FileProject + CrossFileSource + 'a;

    fn handover(
        &self,
        prefix: &FrozenDictionary,
        absent: AbsentWord,
        vocabularies: &[TransferVocabulary<'_>],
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
}

fn two_rule_cross_file_request(corpus: Corpus, root: PathBuf) -> CorpusQueryRequest {
    let mut req = matrix_request(Vec::new());
    req.corpus = corpus;
    req.root = root;
    let second_id = RuleId::try_from(WrittenText::from("r2".to_owned())).expect("valid rule id");
    let _prev = req.rules.insert(second_id, matrix_named_query());
    req
}

fn fnv1a_fingerprint(bytes: &[u8]) -> DependencyFingerprint {
    let mut hash = FNV1A_OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u128::from(byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    DependencyFingerprint::from(hash)
}

#[test]
fn physical_project_cross_file_lazy_read_records_failures_and_digest_mismatches() {
    for mode in [
        SecondReadDivergence::LazyDeleted,
        SecondReadDivergence::LazySameSizeMutated,
    ] {
        let reads = Arc::new(AtomicUsize::new(0_usize));
        let cache = CacheFake::new();
        let rec = Recorder::default();
        let state = ScriptedCrossFileState {
            lazy_read_path: Some("src.txt".to_owned()),
            ..ScriptedCrossFileState::default()
        };
        let svc = test_pipeline(
            route_factory::new(rec.clone()),
            PipelineParts {
                scan: MatrixScan {
                    project: PhantomData,
                    instruments: rec.clone(),
                    scans: Arc::new(AtomicUsize::new(0_usize)),
                    action: MatrixScanAction::Deliver,
                },
                cross_file: scripted_cross_file(rec.clone(), state.clone()),
                language: MatrixLanguage,
                load: MatrixLoad {
                    calls: Arc::new(AtomicUsize::new(0_usize)),
                    second_rule_project_only: true,
                },
                corpus: SecondReadDivergingCorpus {
                    reads: Arc::clone(&reads),
                    mode,
                },
                path_globs: globset_globs::new(rec.clone()),
                cache: cache.clone(),
                session_report: SessionReportFake::default(),
                refusal: RefusalFake::unspanned(),
                scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
            },
            RowKeeping::OnePerKey,
            UnclaimedPolicy::Ignore,
            rec,
        );
        let req = two_rule_cross_file_request(
            Corpus::Disk(CorpusListing::Walked),
            PathBuf::from("/repo"),
        );
        let report = svc
            .execute(vec![req])
            .remove(0_usize)
            .expect("pipeline succeeds with recorded unread failure");
        assert_eq!(
            reads.load(Ordering::SeqCst),
            2_usize,
            "scan reads once (b\"ORIG\") and cross-file lazy read reads second time"
        );
        let outcomes = state.lazy_read_outcomes.lock().expect("lock outcomes");
        assert_eq!(
            outcomes.as_slice(),
            &[ProjectSource::Unavailable],
            "cross-file lazy read divergence must return Unavailable"
        );
        assert_eq!(
            report.unread.len(),
            1_usize,
            "lazy read divergence must be recorded in report.unread"
        );
        assert_eq!(report.unread[0_usize].path.as_ref(), "src.txt");
        if matches!(mode, SecondReadDivergence::LazySameSizeMutated) {
            assert!(
                report.unread[0_usize]
                    .reason
                    .as_ref()
                    .contains("changed while reading"),
                "same-size same-stamp content mutation must record unstable read failure, got {:?}",
                report.unread[0_usize].reason
            );
            assert!(
                cache.read().expect("cache read").scopes.is_empty(),
                "unstable cross-file lazy read must suppress cache publication"
            );
        }
    }
}

#[test]
fn newly_created_project_marker_invalidates_warm_cache_hit_on_same_owner() {
    let dir = TempDir::new().expect("tempdir");
    fs::write(dir.path().join("src.txt"), b"hello\n").expect("write src.txt");
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let cache = CacheFake::new();
    let rec = Recorder::default();
    let state = ScriptedCrossFileState {
        observe_marker: Some("project.marker".to_owned()),
        ..ScriptedCrossFileState::default()
    };
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::clone(&scans),
                action: MatrixScanAction::Deliver,
            },
            cross_file: scripted_cross_file(rec.clone(), state),
            language: MatrixLanguage,
            load: MatrixLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
                second_rule_project_only: true,
            },
            corpus: ignore_corpus::new(root, Vec::new(), SkippedDirs::default(), rec.clone()),
            path_globs: globset_globs::new(rec.clone()),
            cache,
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec,
    );
    let req = two_rule_cross_file_request(
        Corpus::Disk(CorpusListing::Listed(PathList::from(vec![FilePath::from(
            "src.txt".to_owned(),
        )]))),
        dir.path().to_path_buf(),
    );
    let _cold = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("cold ok");
    assert_eq!(scans.load(Ordering::SeqCst), 1_usize);
    let _warm = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("warm ok");
    assert_eq!(
        scans.load(Ordering::SeqCst),
        1_usize,
        "unchanged project marker must hit warm cache on same owner"
    );

    fs::write(dir.path().join("project.marker"), b"marker-v1\n").expect("create project.marker");
    let _after_marker = svc
        .execute(vec![req])
        .remove(0_usize)
        .expect("post-marker ok");
    assert_eq!(
        scans.load(Ordering::SeqCst),
        2_usize,
        "newly created project marker must invalidate warm cache hit on the SAME owner"
    );
}

fn seed_consulted_dependency_state(state: &ScriptedCrossFileState, bytes: &[u8]) {
    *state.emitted_dependencies.lock().expect("lock deps") = vec![RequestDependencies {
        request: RequestPlace::from(0_u32),
        consulted: vec![ProjectDependency {
            path: FilePath::from("dep.lock".to_owned()),
            state: ProjectDependencyState::Present(fnv1a_fingerprint(bytes)),
        }],
        observed: Vec::new(),
    }];
}

#[test]
fn cross_file_consulted_dependency_edit_invalidates_cache_and_preserves_unread() {
    let dir = TempDir::new().expect("tempdir");
    fs::write(dir.path().join("src.txt"), b"hello\n").expect("write src.txt");
    let dep_path = dir.path().join("dep.lock");
    fs::write(&dep_path, b"v1").expect("write dep.lock v1");
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let cache = CacheFake::new();
    let rec = Recorder::default();
    let state = ScriptedCrossFileState::default();
    seed_consulted_dependency_state(&state, b"v1");
    *state.emitted_unread.lock().expect("lock unread") = vec![RequestUnread {
        request: RequestPlace::from(0_u32),
        files: Box::new([Refused {
            path: FilePath::from("dep.lock".to_owned()),
            reason: ToolMessage::from("partial project note".to_owned()),
        }]),
    }];
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::clone(&scans),
                action: MatrixScanAction::Deliver,
            },
            cross_file: scripted_cross_file(rec.clone(), state.clone()),
            language: MatrixLanguage,
            load: MatrixLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
                second_rule_project_only: true,
            },
            corpus: ignore_corpus::new(
                root.clone(),
                Vec::new(),
                SkippedDirs::default(),
                rec.clone(),
            ),
            path_globs: globset_globs::new(rec.clone()),
            cache: cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec.clone(),
    );
    let req = two_rule_cross_file_request(
        Corpus::Disk(CorpusListing::Listed(PathList::from(vec![FilePath::from(
            "src.txt".to_owned(),
        )]))),
        dir.path().to_path_buf(),
    );
    let cold = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("cold ok");
    assert_eq!(scans.load(Ordering::SeqCst), 1_usize);
    assert!(cold.unread.iter().any(|unread| {
        unread.path.as_ref() == "dep.lock" && unread.reason.as_ref() == "partial project note"
    }));
    assert_eq!(cache.read().expect("cache read").scopes.len(), 1_usize);

    let warm = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("warm ok");
    assert_eq!(scans.load(Ordering::SeqCst), 1_usize);
    assert!(warm.unread.iter().any(|unread| {
        unread.path.as_ref() == "dep.lock" && unread.reason.as_ref() == "partial project note"
    }));

    fs::write(&dep_path, b"v2").expect("write dep.lock v2");
    seed_consulted_dependency_state(&state, b"v2");
    let _after_edit = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("after edit ok");
    assert_eq!(scans.load(Ordering::SeqCst), 2_usize);
    check_unvalidatable_consulted_dependency_skips_publish(root, req, rec);
}

fn check_unvalidatable_consulted_dependency_skips_publish(
    root: RootPath,
    req: CorpusQueryRequest,
    rec: Recorder,
) {
    let unvalidatable_cache = CacheFake::new();
    let bad_state = ScriptedCrossFileState::default();
    bad_state
        .emitted_dependencies
        .lock()
        .expect("lock deps")
        .push(RequestDependencies {
            request: RequestPlace::from(0_u32),
            consulted: vec![ProjectDependency {
                path: FilePath::from("dep.lock".to_owned()),
                state: ProjectDependencyState::Present(DependencyFingerprint::from(
                    0xdead_beef_u128,
                )),
            }],
            observed: Vec::new(),
        });
    let svc_bad = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: scripted_cross_file(rec.clone(), bad_state),
            language: MatrixLanguage,
            load: MatrixLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
                second_rule_project_only: true,
            },
            corpus: ignore_corpus::new(root, Vec::new(), SkippedDirs::default(), rec.clone()),
            path_globs: globset_globs::new(rec.clone()),
            cache: unvalidatable_cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec,
    );
    let _unvalidatable = svc_bad.execute(vec![req]).remove(0_usize).expect("ok");
    assert!(
        unvalidatable_cache
            .read()
            .expect("cache read")
            .scopes
            .is_empty(),
        "unvalidatable consulted dependency must decline cache publication"
    );
}

fn seed_ancestor_dep(
    state: &ScriptedCrossFileState,
    path: &FilePath,
    dep_state: ProjectDependencyState,
) {
    *state.emitted_dependencies.lock().expect("lock deps") = vec![RequestDependencies {
        request: RequestPlace::from(0_u32),
        consulted: vec![ProjectDependency {
            path: path.clone(),
            state: dep_state,
        }],
        observed: Vec::new(),
    }];
}

#[test]
fn cross_file_ancestor_consulted_dependency_caches_and_invalidates_on_change() {
    let outer = TempDir::new().expect("outer tempdir");
    let repo = outer.path().join("repo");
    fs::create_dir_all(&repo).expect("create repo dir");
    fs::write(repo.join("src.txt"), b"hello\n").expect("write src.txt");
    let root = RootPath::from(repo.to_string_lossy().into_owned());
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let cache = CacheFake::new();
    let rec = Recorder::default();
    let state = ScriptedCrossFileState::default();
    let ancestor = FilePath::from("../.workspace/settings.cfg".to_owned());
    seed_ancestor_dep(&state, &ancestor, ProjectDependencyState::Missing);
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::clone(&scans),
                action: MatrixScanAction::Deliver,
            },
            cross_file: scripted_cross_file(rec.clone(), state.clone()),
            language: MatrixLanguage,
            load: MatrixLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
                second_rule_project_only: true,
            },
            corpus: ignore_corpus::new(root, Vec::new(), SkippedDirs::default(), rec.clone()),
            path_globs: globset_globs::new(rec.clone()),
            cache: cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec,
    );
    let req = two_rule_cross_file_request(
        Corpus::Disk(CorpusListing::Listed(PathList::from(vec![FilePath::from(
            "src.txt".to_owned(),
        )]))),
        repo,
    );

    let _cold = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("cold");
    assert_eq!(scans.load(Ordering::SeqCst), 1_usize);
    assert_eq!(cache.read().expect("cache read").scopes.len(), 1_usize);
    let _warm = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("warm");
    assert_eq!(scans.load(Ordering::SeqCst), 1_usize);

    let cfg_dir = outer.path().join(".workspace");
    fs::create_dir_all(&cfg_dir).expect("create outer/.workspace");
    let config_path = cfg_dir.join("settings.cfg");
    let v1 = b"[build]\ntarget-dir = \"out\"\n";
    fs::write(&config_path, v1).expect("create ancestor config");
    seed_ancestor_dep(
        &state,
        &ancestor,
        ProjectDependencyState::Present(fnv1a_fingerprint(v1)),
    );
    let _after_create = svc.execute(vec![req.clone()]).remove(0_usize).expect("v1");
    assert_eq!(scans.load(Ordering::SeqCst), 2_usize);
    let _warm_present = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("v1 warm");
    assert_eq!(scans.load(Ordering::SeqCst), 2_usize);

    let v2 = b"[build]\ntarget-dir = \"out2\"\n";
    fs::write(&config_path, v2).expect("edit ancestor config");
    seed_ancestor_dep(
        &state,
        &ancestor,
        ProjectDependencyState::Present(fnv1a_fingerprint(v2)),
    );
    let _after_edit = svc.execute(vec![req]).remove(0_usize).expect("v2");
    assert_eq!(scans.load(Ordering::SeqCst), 3_usize);
}

#[test]
fn closed_inventory_listed_is_honored_including_empty_and_extra_paths() {
    let rec = Recorder::default();
    let state = ScriptedCrossFileState::default();
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: scripted_cross_file(rec.clone(), state.clone()),
            language: MatrixLanguage,
            load: MatrixLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
                second_rule_project_only: true,
            },
            corpus: CorpusFake::from_files(vec![CorpusFile {
                executable: FileExecutable::PosixNotExecutable,
                path: FilePath::from("a.txt".to_owned()),
                bytes: OwnedFileBytes::from(&b"hello"[..]),
            }]),
            path_globs: globset_globs::new(rec.clone()),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec,
    );

    // Case A: explicitly empty ProjectInventory::Listed([]) must NOT fall back to slot.files.
    let mut empty_req =
        two_rule_cross_file_request(Corpus::Disk(CorpusListing::Walked), PathBuf::from("/repo"));
    empty_req.project_inputs.inventory = ClosedInventory::Listed(PathList::from(Vec::new()));
    let _empty_report = svc
        .execute(vec![empty_req])
        .remove(0_usize)
        .expect("empty ok");
    assert_eq!(
        state
            .population_inventories
            .lock()
            .expect("lock")
            .last()
            .cloned(),
        Some(Vec::new()),
        "project_population must receive empty inventory when ClosedInventory::Listed([]) is set"
    );
    assert_eq!(
        state
            .cross_file_inventories
            .lock()
            .expect("lock")
            .last()
            .cloned(),
        Some(Vec::new()),
        "cross_file must receive empty inventory_files when ClosedInventory::Listed([]) is set"
    );

    assert_eq!(
        state
            .cross_file_subjects
            .lock()
            .expect("lock")
            .last()
            .cloned(),
        Some(Vec::new()),
        "cross_file subjects must be restricted to empty inventory when ClosedInventory::Listed([]) is set"
    );
    check_unsorted_listed_inventory(&svc, &state);
}

fn check_unsorted_listed_inventory(svc: &impl BatchServicePort, state: &ScriptedCrossFileState) {
    let mut listed_req =
        two_rule_cross_file_request(Corpus::Disk(CorpusListing::Walked), PathBuf::from("/repo"));
    listed_req.project_inputs.inventory = ClosedInventory::Listed(PathList::from(vec![
        FilePath::from("z_extra.txt".to_owned()),
        FilePath::from("a.txt".to_owned()),
        FilePath::from("z_extra.txt".to_owned()),
    ]));
    let _listed_report = svc
        .execute(vec![listed_req])
        .remove(0_usize)
        .expect("listed ok");
    assert_eq!(
        state
            .population_inventories
            .lock()
            .expect("lock")
            .last()
            .cloned(),
        Some(vec![
            FilePath::from("a.txt".to_owned()),
            FilePath::from("z_extra.txt".to_owned()),
        ]),
        "project_population must receive sorted, deduplicated inventory"
    );
    let inv = state
        .cross_file_inventories
        .lock()
        .expect("lock")
        .last()
        .cloned()
        .expect("recorded inventory");
    let subjects = state
        .cross_file_subjects
        .lock()
        .expect("lock")
        .last()
        .cloned()
        .expect("recorded subjects");
    assert_eq!(inv.len(), 2_usize);
    assert_eq!(inv[0_usize].0.as_ref(), "a.txt");
    assert_eq!(inv[1_usize].0.as_ref(), "z_extra.txt");
    assert_eq!(subjects.len(), 1_usize);
    assert_eq!(subjects[0_usize].0.as_ref(), "a.txt");
    assert_eq!(inv[0_usize].1, subjects[0_usize].1);
    assert_ne!(inv[0_usize].1, inv[1_usize].1);
}

#[test]
fn extra_listed_inventory_path_creation_and_deletion_invalidates_warm_cache() {
    let dir = TempDir::new().expect("tempdir");
    fs::write(dir.path().join("a.txt"), b"hello\n").expect("write a.txt");
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let cache = CacheFake::new();
    let rec = Recorder::default();
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::clone(&scans),
                action: MatrixScanAction::Deliver,
            },
            cross_file: scripted_cross_file(rec.clone(), ScriptedCrossFileState::default()),
            language: MatrixLanguage,
            load: MatrixLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
                second_rule_project_only: true,
            },
            corpus: ignore_corpus::new(root, Vec::new(), SkippedDirs::default(), rec.clone()),
            path_globs: globset_globs::new(rec.clone()),
            cache,
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec,
    );
    let mut req = two_rule_cross_file_request(
        Corpus::Disk(CorpusListing::Listed(PathList::from(vec![FilePath::from(
            "a.txt".to_owned(),
        )]))),
        dir.path().to_path_buf(),
    );
    req.project_inputs.inventory = ClosedInventory::Listed(PathList::from(vec![
        FilePath::from("extra.txt".to_owned()),
        FilePath::from("a.txt".to_owned()),
    ]));
    let _cold = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("cold");
    assert_eq!(scans.load(Ordering::SeqCst), 1_usize);
    let _warm = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("warm");
    assert_eq!(scans.load(Ordering::SeqCst), 1_usize);

    fs::write(dir.path().join("extra.txt"), b"added\n").expect("create extra.txt");
    let _after_create = svc
        .execute(vec![req.clone()])
        .remove(0_usize)
        .expect("after create");
    assert_eq!(
        scans.load(Ordering::SeqCst),
        2_usize,
        "creating extra listed inventory path must invalidate warm cache"
    );

    fs::remove_file(dir.path().join("extra.txt")).expect("remove extra.txt");
    let _after_delete = svc
        .execute(vec![req])
        .remove(0_usize)
        .expect("after delete");
    assert_eq!(
        scans.load(Ordering::SeqCst),
        3_usize,
        "deleting extra listed inventory path must invalidate warm cache"
    );
}

#[test]
fn given_only_disk_access_never_probes_physical_disk() {
    let dir = TempDir::new().expect("tempdir");
    fs::write(dir.path().join("disk_marker.txt"), b"disk\n").expect("write disk_marker.txt");
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let rec = Recorder::default();
    let state = ScriptedCrossFileState {
        observe_marker: Some("disk_marker.txt".to_owned()),
        lazy_read_path: Some("a.txt".to_owned()),
        ..ScriptedCrossFileState::default()
    };
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: scripted_cross_file(rec.clone(), state),
            language: MatrixLanguage,
            load: MatrixLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
                second_rule_project_only: true,
            },
            corpus: ignore_corpus::new(root, Vec::new(), SkippedDirs::default(), rec.clone()),
            path_globs: globset_globs::new(rec.clone()),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec.clone(),
    );
    let mut req = two_rule_cross_file_request(
        Corpus::Given(vec![CaseSource {
            path: FilePath::from("a.txt".to_owned()),
            text: SourceText::from("inline"),
            executable: FileExecutable::PosixNotExecutable,
        }]),
        dir.path().to_path_buf(),
    );
    req.project_inputs.inventory = ClosedInventory::Listed(PathList::from(vec![
        FilePath::from("a.txt".to_owned()),
        FilePath::from("disk_marker.txt".to_owned()),
    ]));
    let _report = svc.execute(vec![req]).remove(0_usize).expect("given ok");
    let snap = rec.snapshot().expect("balanced spans");
    let disk_probes: u64 = snap
        .threads
        .values()
        .flat_map(|thread| {
            ["corpus.observe_entry", "corpus.stat", "corpus.read"]
                .into_iter()
                .filter_map(|pt| thread.points.get(pt))
                .map(|point| point.calls)
        })
        .sum();
    assert_eq!(
        disk_probes, 0_u64,
        "DiskAccess::GivenOnly must perform zero physical disk probes"
    );
}

#[test]
fn conflicting_entry_observations_suppress_cache_publish() {
    let dir = TempDir::new().expect("tempdir");
    fs::write(dir.path().join("src.txt"), b"hello\n").expect("write src.txt");
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let cache = CacheFake::new();
    let rec = Recorder::default();
    let state = ScriptedCrossFileState::default();
    *state.emitted_dependencies.lock().expect("lock deps") = vec![
        RequestDependencies {
            request: RequestPlace::from(0_u32),
            consulted: Vec::new(),
            observed: vec![EntryObservation {
                path: FilePath::from("project.marker".to_owned()),
                state: ObservedEntryState::Missing,
            }],
        },
        RequestDependencies {
            request: RequestPlace::from(0_u32),
            consulted: Vec::new(),
            observed: vec![EntryObservation {
                path: FilePath::from("project.marker".to_owned()),
                state: ObservedEntryState::File,
            }],
        },
    ];
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: scripted_cross_file(rec.clone(), state),
            language: MatrixLanguage,
            load: MatrixLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
                second_rule_project_only: true,
            },
            corpus: ignore_corpus::new(root, Vec::new(), SkippedDirs::default(), rec.clone()),
            path_globs: globset_globs::new(rec.clone()),
            cache: cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec,
    );
    let req = two_rule_cross_file_request(
        Corpus::Disk(CorpusListing::Walked),
        dir.path().to_path_buf(),
    );
    let _report = svc.execute(vec![req]).remove(0_usize).expect("ok");
    assert!(
        cache.read().expect("cache read").scopes.is_empty(),
        "conflicting entry observations within a slot must suppress cache publication"
    );
}

#[test]
fn build_project_inventory_files_single_probe_detects_prior_observation_conflict() {
    let dir = TempDir::new().expect("tempdir");
    fs::write(dir.path().join("a.txt"), b"hello\n").expect("write a.txt");
    let extra_path = dir.path().join("extra.txt");
    let root = RootPath::from(dir.path().to_string_lossy().into_owned());
    let cache = CacheFake::new();
    let rec = Recorder::default();
    let state = ScriptedCrossFileState::default();
    let recorded_entries = Arc::clone(&state.cross_file_inventory_entries);
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::ObserveThenCreate {
                    path: "extra.txt".to_owned(),
                    disk_file: extra_path,
                },
            },
            cross_file: scripted_cross_file(rec.clone(), state),
            language: MatrixLanguage,
            load: MatrixLoad {
                calls: Arc::new(AtomicUsize::new(0_usize)),
                second_rule_project_only: true,
            },
            corpus: ignore_corpus::new(root, Vec::new(), SkippedDirs::default(), rec.clone()),
            path_globs: globset_globs::new(rec.clone()),
            cache: cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec.clone(),
    );
    let mut req = two_rule_cross_file_request(
        Corpus::Disk(CorpusListing::Walked),
        dir.path().to_path_buf(),
    );
    req.project_inputs.inventory = ClosedInventory::Listed(PathList::from(vec![
        FilePath::from("a.txt".to_owned()),
        FilePath::from("extra.txt".to_owned()),
    ]));
    let _report = svc.execute(vec![req]).remove(0_usize).expect("ok");

    let entries = recorded_entries.lock().expect("lock inventory entries");
    assert_eq!(entries.len(), 1_usize);
    assert!(
        entries[0_usize].contains(&RecordedInventoryEntry {
            path: FilePath::from("extra.txt".to_owned()),
            kind: RecordedInventoryKind::OnDisk,
        }),
        "engine must receive extra.txt as OnDisk matching the live single probe: {:?}",
        entries[0_usize]
    );
    let snap = rec.snapshot().expect("balanced spans");
    let stat_calls: u64 = snap
        .threads
        .values()
        .filter_map(|thread| thread.points.get("corpus.stat"))
        .map(|point| point.calls)
        .sum();
    assert_eq!(
        stat_calls, 0_u64,
        "build_project_inventory_files must use a single observe_entry probe without a second corpus.stat probe"
    );
    assert!(
        cache.read().expect("cache read").scopes.is_empty(),
        "prior scan observation (Missing) disagreeing with build_project_inventory_files (File) must suppress cache publication"
    );
}

fn run_giant_gate_worker(
    worker: usize,
    limit: Count,
    gate: &MaxConcurrentGiantFiles,
    in_flight: &AtomicUsize,
    peak: &AtomicUsize,
    seen: &Mutex<Vec<FileIndex>>,
    start_barrier: &Barrier,
) {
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
        if let Some(permit) = service::test_giant_enter_or_defer(gate, file_index, limit) {
            record(file_index);
            drop(permit);
        }
        if let Some(claim) = service::test_giant_try_take_deferred(gate, limit) {
            record(claim.file_index);
            drop(claim.permit);
        }
    }
    while let Some(claim) = service::test_giant_wait_take_deferred(gate, limit) {
        record(claim.file_index);
        drop(claim.permit);
    }
}

#[test]
fn giant_file_gate_caps_concurrency_drains_deferred_and_recovers_on_panic() {
    let limit = Count::from(2_usize);
    let gate = Arc::new(service::test_giant_gate());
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
                run_giant_gate_worker(
                    worker,
                    limit,
                    &gate,
                    &in_flight,
                    &peak,
                    &seen,
                    &start_barrier,
                );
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

    // Prove the real production RAII GiantFilePermit releases and wakes a blocked waiter on unwind
    // with zero manual release calls.
    let single_limit = Count::from(1_usize);
    let single_gate = Arc::new(service::test_giant_gate());
    let waiter_started = Arc::new(Barrier::new(2_usize));
    let completed = Arc::new(Mutex::new(Vec::<FileIndex>::new()));
    std::thread::scope(|scope| {
        let permit = service::test_giant_enter_or_defer(
            &single_gate,
            FileIndex::from(0_usize),
            single_limit,
        )
        .expect("first giant file acquires sole permit");
        assert!(
            service::test_giant_enter_or_defer(
                &single_gate,
                FileIndex::from(1_usize),
                single_limit
            )
            .is_none(),
            "second giant file defers while sole permit is held"
        );
        let waiter_gate = Arc::clone(&single_gate);
        let waiter_barrier = Arc::clone(&waiter_started);
        let waiter_completed = Arc::clone(&completed);
        let waiter = scope.spawn(move || {
            let _sync = waiter_barrier.wait();
            let Some(claim) = service::test_giant_wait_take_deferred(&waiter_gate, single_limit)
            else {
                panic!("waiter must receive deferred giant file after holder unwinds");
            };
            waiter_completed
                .lock()
                .expect("completed lock")
                .push(claim.file_index);
            drop(claim.permit);
        });
        let _sync = waiter_started.wait();
        let panic_res = std::panic::catch_unwind(AssertUnwindSafe(move || {
            let _held = permit;
            panic!("simulated worker panic");
        }));
        let Err(payload) = panic_res;
        assert_eq!(
            payload.downcast_ref::<&str>(),
            Some(&"simulated worker panic")
        );
        waiter
            .join()
            .expect("waiting worker must wake on permit Drop and complete without deadlock");
    });
    assert_eq!(
        *completed.lock().expect("completed lock"),
        vec![FileIndex::from(1_usize)],
        "waiting worker must complete the deferred giant file after RAII Drop on unwind"
    );
    let reacquired =
        service::test_giant_enter_or_defer(&single_gate, FileIndex::from(2_usize), single_limit);
    assert!(
        reacquired.is_some(),
        "sole permit must remain acquirable after holder unwind and waiter drain"
    );
}

#[derive(Clone, Debug)]
struct OverBudgetScan<P, H>(Recorder, PhantomData<fn() -> (P, H)>);

struct OverBudgetScanPrep;

impl<'a, 'p, P, H, W> From<(&'a OverBudgetScan<P, H>, &'p [H], &'p [W], &'p W)>
    for OverBudgetScanPrep
{
    fn from(_: (&'a OverBudgetScan<P, H>, &'p [H], &'p [W], &'p W)) -> Self {
        Self
    }
}

impl<'p> ScanPreparationServicePort<'p> for OverBudgetScanPrep {
    type Shared = ();
    fn share(self, _inputs: ScanInputs<'p>) -> Self::Shared {}
}

struct OverBudgetScanSession;

impl<'a, P, H, O, X>
    From<(
        &'a OverBudgetScan<P, H>,
        &'a [P],
        &'a O,
        &'a mut X,
        &'a mut MatrixScratch,
    )> for OverBudgetScanSession
{
    fn from(
        _: (
            &'a OverBudgetScan<P, H>,
            &'a [P],
            &'a O,
            &'a mut X,
            &'a mut MatrixScratch,
        ),
    ) -> Self {
        Self
    }
}

impl ScanSessionServicePort<FakeAnswers> for OverBudgetScanSession {
    fn scan(self, file: ScanFile<'_>, findings: &mut FileAnswers<FakeAnswers>) -> ScanResult {
        for enabled in file.rules.rules {
            findings.rules.push(RuleOutcome {
                binding: enabled.binding,
                answer: RuleAnswer::Refused(FileRefusal::OverBudget),
            });
        }
        ScanResult {
            counters: ScanCounters::default(),
            status: Ok(()),
        }
    }
}

impl<P: ProjectTablesServicePort<Recorder>, H: HostTablesServicePort> ScanWorkers
    for OverBudgetScan<P, H>
{
    type Instruments = Recorder;
    type Store = FakeStore;
    type Host = H;
    type Project = P;
    type Shared<'p> = ();
    type Scratch<'s>
        = MatrixScratch
    where
        Self: 's;
    type Preparation<'a, 'p, W>
        = OverBudgetScanPrep
    where
        Self: 'a,
        Self::Host: 'p,
        W: SourceWordsServicePort + 'p;

    fn open<'s, 'p>(
        &'s self,
        _shared: &'s Self::Shared<'p>,
        _share: WorkerShare,
        _rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        'p: 's,
    {
        MatrixScratch
    }
}

impl<P: ProjectTablesServicePort<Recorder>, H: HostTablesServicePort> ScanServicePort
    for OverBudgetScan<P, H>
{
    type Session<'a, 's, O, X>
        = OverBudgetScanSession
    where
        Self: 's,
        's: 'a,
        O: FileProject + 'a,
        X: CrossFileSink<Self::Store, Self::Instruments> + 'a,
        Self::Project: 'a;

    fn instruments(&self) -> &Self::Instruments {
        &self.0
    }
}

#[test]
fn scan_failure_after_rows_rejects_request_without_cache_publish() {
    let rec = Recorder::default();
    let cache = CacheFake::new();
    let scans = Arc::new(AtomicUsize::new(0_usize));
    let failure = ScanError::Walk(WalkError::Library);
    let svc = test_pipeline(
        route_factory::new((rec.clone()).clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::clone(&scans),
                action: MatrixScanAction::FailAfterRows(BTreeMap::from([
                    ("a.txt".to_owned(), failure.clone()),
                    ("z.txt".to_owned(), ScanError::NotDelivered),
                ])),
            },
            cross_file: matrix_cross_file(rec.clone()),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: globset_globs::new(rec.clone()),
            cache: cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(2_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec.clone(),
    );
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
        matches!(batch.as_slice(), [Err(PipelineError::Execution { .. }), Ok(report)] if report.decoded.rows.len() == 1),
        "a failed request cannot suppress a successful sibling"
    );
    assert_eq!(scans.load(Ordering::SeqCst), 4, "retry ran a fresh scan");
}

#[test]
fn refuses_over_budget_without_panic_or_cache_publish() {
    let rec = Recorder::default();
    let cache = CacheFake::new();
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: OverBudgetScan(rec.clone(), PhantomData),
            cross_file: matrix_cross_file(rec.clone()),
            language: MatrixLanguage,
            load: MatrixLoad::default(),
            corpus: CorpusFake::from_files(Vec::new()),
            path_globs: globset_globs::new(rec.clone()),
            cache: cache.clone(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec,
    );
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
    let rec = Recorder::default();
    let lang_port = full_stack::ext_language_port_with(rec.clone());
    let svc = test_pipeline(
        route_factory::new(rec.clone()),
        PipelineParts {
            scan: MatrixScan {
                project: PhantomData,
                instruments: rec.clone(),
                scans: Arc::new(AtomicUsize::new(0_usize)),
                action: MatrixScanAction::Deliver,
            },
            cross_file: matrix_cross_file(rec.clone()),
            language: lang_port,
            load: MatrixLoad::default(),
            corpus: CorpusFake::from_files(vec![CorpusFile {
                executable: FileExecutable::PosixNotExecutable,
                path: FilePath::from("src.ext".to_owned()),
                bytes: OwnedFileBytes::from(&b"hello"[..]),
            }]),
            path_globs: globset_globs::new(rec.clone()),
            cache: CacheFake::new(),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler: SchedulerFake::with_workers(WorkerCount::from(1_u32)),
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Ignore,
        rec,
    );
    let mut req = matrix_request(Vec::new());
    req.corpus = Corpus::Disk(CorpusListing::Walked);
    let report = svc
        .execute(vec![req])
        .remove(0_usize)
        .expect("closed-needs execution succeeds");
    assert_eq!(report.decoded.rows.len(), 1_usize);
}

fn scheduled_request() -> CorpusQueryRequest {
    let root = Path::new("workspace");
    let local = RyoQlQuery::try_from(QueryView::from(
        "let funcs = select * from \"function\"; emit funcs subject file key(span);",
    ))
    .expect("local query");
    let project = RyoQlQuery::try_from(QueryView::from(
        "let files = select path from \"filesystem.file\"; emit files subject path key(path);",
    ))
    .expect("cross-file query");
    let mut request = full_disk_request(root, "functions", local);
    for rule in request.rules.values_mut() {
        rule.applicability = QueryApplicability::AcceptedSyntax;
    }
    request
        .rules
        .extend(full_disk_request(root, "inventory", project).rules);
    request
}

#[derive(Debug, PartialEq, Eq)]
struct ScheduledRound {
    report: PipelineReport,
    reads: usize,
    snapshot: Kept,
}

fn function_names(report: &PipelineReport) -> Vec<&str> {
    report
        .decoded
        .rows
        .iter()
        .flat_map(|row| &row.columns)
        .filter_map(|column| match &column.value {
            Slot::Value(DecodedCell::Symbol(name)) if column.name.as_ref() == "name" => {
                Some(name.as_ref())
            }
            Slot::Value(_) | Slot::Nothing => None,
        })
        .collect()
}

fn assert_cold_round(cold: &ScheduledRound, corpus: &ScheduledCorpus) {
    let count = corpus.files.len();
    assert_eq!(cold.snapshot.scopes.len(), 1);
    assert_eq!(cold.report.unread, Vec::new());
    assert!(function_names(&cold.report).contains(&"fn_old"));
    assert_eq!(
        cold.report
            .decoded
            .rows
            .iter()
            .filter(|row| row.rule.to_string() == "inventory")
            .count(),
        count
    );
    assert!(
        cold.report
            .decoded
            .skipped
            .iter()
            .any(|item| item.path == corpus.broken && item.reason == SkipReason::SyntaxError)
    );
    assert!(
        cold.report
            .decoded
            .unknowns
            .iter()
            .any(|item| item.path == corpus.partial)
    );
}

fn assert_failed_reads(fault: &ScheduledRound, corpus: &ScheduledCorpus) {
    assert_eq!(fault.report.unread.len(), 2);
    for (path, reason) in [
        (&corpus.denied, "permission denied"),
        (&corpus.deleted, "deleted after admission"),
    ] {
        assert!(
            fault
                .report
                .unread
                .iter()
                .any(|item| &item.path == path && item.reason.as_ref().contains(reason))
        );
        assert!(
            !fault
                .report
                .decoded
                .rows
                .iter()
                .any(|row| row.rule.to_string() == "functions"
                    && row.subject == Slot::Value(DecodedCell::File(path.clone())))
        );
    }
}

fn worker_schedule(seed: u64, workers: u32, clock: EditClock) -> Vec<ScheduledRound> {
    let corpus = ScheduledCorpus::seeded(seed, clock);
    let dir = TempDir::new().expect("cache root");
    let location = CacheLocation {
        directory: CacheDirectory(dir.path().to_owned()),
        build: CacheBuild::Explicit(BuildIdentity::from("simulation")),
    };
    let cache = file_cache::new(location.clone(), Off);
    let scheduler = rayon_scheduler::new(WorkersAsked::from(workers), Off);
    assert_eq!(u32::from(scheduler.slots()), workers);
    let service = test_pipeline(
        route_factory::new(Off),
        PipelineParts {
            scan: full_stack::build_scan_service(),
            cross_file: full_stack::build_cross_file_service(),
            language: full_stack::ext_language_port(),
            load: uncached_load(FullProgramsLoad, Off),
            corpus: corpus.clone(),
            path_globs: globset_globs::new(Off),
            cache: file_cache::new(location, Off),
            session_report: SessionReportFake::default(),
            refusal: RefusalFake::unspanned(),
            scheduler,
        },
        RowKeeping::OnePerKey,
        UnclaimedPolicy::Report,
        Off,
    );
    let request = scheduled_request();
    let run = |expected_reads: RangeInclusive<usize>| {
        let report = service
            .execute(vec![request.clone()])
            .remove(0)
            .expect("query succeeds");
        let reads = corpus.reads.swap(0, Ordering::SeqCst);
        assert!(
            expected_reads.contains(&reads),
            "seed {seed}, workers {workers}, reads {reads}"
        );
        ScheduledRound {
            report,
            reads,
            snapshot: cache.read().expect("snapshot"),
        }
    };
    let count = corpus.files.len();
    let cold = run(count..=count * 2);
    assert_cold_round(&cold, &corpus);
    let warm = run(0..=0);
    assert_eq!(warm.report, cold.report);
    assert_eq!(warm.snapshot, cold.snapshot);

    corpus.edited.store(true, Ordering::SeqCst);
    corpus.failing.store(true, Ordering::SeqCst);
    let fault = run(count..=count * 2);
    assert_eq!(fault.snapshot, cold.snapshot);
    assert_failed_reads(&fault, &corpus);
    corpus.failing.store(false, Ordering::SeqCst);
    let repaired = run(count..=count * 2);
    assert_eq!(repaired.report.unread, Vec::new());
    assert_eq!(repaired.snapshot.scopes.len(), 2);
    let names = function_names(&repaired.report);
    assert!(names.contains(&"fn_new") && !names.contains(&"fn_old"));
    let hit = run(0..=0);
    assert_eq!(hit.report, repaired.report);
    assert_eq!(hit.snapshot, repaired.snapshot);

    // A valid outer checksum cannot make a torn old answer under the new key usable.
    let mut damaged = repaired.snapshot.clone();
    let old = cold.snapshot.scopes[0].scope.whole.as_ref();
    damaged.scopes[1].scope.whole = KeptRecord::from(old[..old.len() - 1].to_vec());
    cache.keep(&damaged).expect("inject corrupt answer");
    assert_eq!(cache.read().expect("damaged snapshot"), damaged);
    // The same corrupt hit plus failed worker reads must yield exactly the
    // prior fault report and leave the damaged snapshot unpublished.
    corpus.failing.store(true, Ordering::SeqCst);
    let combined = run(count..=count * 2);
    assert_eq!(combined.report, fault.report);
    assert_eq!(combined.snapshot, damaged);
    corpus.failing.store(false, Ordering::SeqCst);
    let rebuilt = run(count..=count * 2);
    assert_eq!(rebuilt, repaired);
    let final_hit = run(0..=0);
    assert_eq!(final_hit, hit);
    vec![
        cold, warm, fault, repaired, hit, combined, rebuilt, final_hit,
    ]
}

#[test]
fn seeded_worker_schedules_match_single_worker_through_faults_and_recovery() {
    for seed in 0..16 {
        let serial = worker_schedule(seed, 1, EditClock::StatusChange);
        for workers in [2, 4, 8] {
            let parallel = worker_schedule(seed, workers, EditClock::StatusChange);
            for (round, (actual, expected)) in parallel.iter().zip(&serial).enumerate() {
                assert_eq!(
                    actual, expected,
                    "seed {seed}, workers {workers}, round {round}"
                );
            }
        }
    }
}

#[test]
fn modified_time_alone_invalidates_a_warm_cache_with_zero_change_time() {
    let serial = worker_schedule(0, 1, EditClock::ModifiedOnly);
    let parallel = worker_schedule(0, 4, EditClock::ModifiedOnly);
    assert_eq!(parallel, serial);
}
