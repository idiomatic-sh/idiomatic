// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive nine-step PipelineService<E> orchestration after extracting key_inputs, engine_plan, and batch_decode domain concepts (nu-hex closes application/pipeline, forbids collaborator parameters on free functions, forbids sibling application imports, and clippy::multiple_inherent_impl forbids splitting inherent impls).

//! Nine-step query execution pipeline (`PipelineService<I>`) owning bounded `SessionCache`,
//! disk-observation recording project bridges, and full scan/cross-file/cache orchestration.
use super::concepts::slot_observer::interface::{
    SlotObserverServicePort, SlotObserverSessionServicePort,
};
use super::concepts::slot_observer::types::ScannedDigests;
use super::concepts::slot_observer::types::WorkerReadFailures;
use super::concepts::slot_observer::types::{ReadMeasurement, SlotProjectInit, SlotProjectPhase};
use super::constants::{
    CHANGED_WHILE_READING_MESSAGE, CROSS_FILE_FAILED_MESSAGE, FNV1A_OFFSET_BASIS, FNV1A_PRIME,
    GIANT_FILE_BYTES, MAX_CONCURRENT_GIANT_FILES, MAX_SCAN_SHARDS, MISSING_PROGRAMS_MESSAGE,
    MISSING_RESULT_MESSAGE, MISSING_SOURCE_MESSAGE, NOT_A_FILE_MESSAGE, RECOGNIZED_LANGUAGE_SEED,
    ROOT_NOT_DIR_MESSAGE, SESSION_CACHE, STAMP_DIGEST_BUFFER_BYTES, STAMP_DIGEST_DOMAIN,
    UNCLAIMED_LANGUAGE_REASON, UNREADABLE_ENTRY_MESSAGE,
};
use super::errors::PipelineError;
use super::interface::{
    BatchServicePort, CheckedPipelineServicePort, PipelineServicePort, SlotProjectServicePort,
};
use super::types::CorpusQueryRequests;
use super::types::SourceWordsLanguage;
use super::types::{
    AdmittedSlot, BatchCounters, CachedAdmission, CachedCatalogDigest, CachedProgramGroup,
    CaseSource, CheckedBatchResult, CorePipelineParts, Corpus, CorpusQueryRequest, DiskAccess,
    Engines, ExecutedSlotReport, GiantGateState, HeldBytes, HeldFile, HeldReadFailure, HeldSource,
    Inventory, ListedSlot, LoadedGroupState, Loading, MaxConcurrentGiantFiles, MaxScanShards,
    ObservationCompleteness, PipelineAdmission, PipelineAnswers, PipelineDomain, PipelineReport,
    PipelineRouting, Planning, Port, PublishEligibility, QueryCount, QueryOutcome, QueryPoint,
    ReadFailureKind, Reporting, RuleGlobs, RuleSelection, ScopeKeys, SelectedCache, SelectedCorpus,
    SelectedRefusal, SelectedRuntime, SelectedSessionReport, SelectedStorage, SessionCache,
    SessionCacheState, UnclaimedPolicy, Unread, WorkerFileDigest, WorkerReadFailure,
};
use super::types::{
    QuerySession, SchedulerVerification, ShardWorkerResult, StampMatch, WorkerScanFailure,
};
use crate::domain::admit::errors::AdmitError;
use crate::domain::admit::interface::AdmitServicePort;
use crate::domain::admit::types::{
    AdmittedRuleSpec, CompatibleGroup, PatternSpelling, RefusalDisposition, ResolvedSourceLanguage,
    SlotHosted, SlotIndex, SourceLanguage,
};
use crate::domain::answer_codec::concepts::key_inputs::interface::KeyInputsServicePort;
use crate::domain::answer_codec::concepts::key_inputs::types::{
    ClosedInventoryKey, CorpusModeKey, ProjectKeyInputs, ProjectRepositoryKey,
};
use crate::domain::answer_codec::interface::AnswerCodecServicePort;
use crate::domain::answer_codec::types::{
    ContentDigest, DigestKey, DiscriminantTag, EncodedPayload, EncodedSlice, ExecutableFlagTag,
    FileKeySeed, FileModeBits, ReadStateTag, ScopeKeySeed, ScopeLanguageSeed, ScopePayload,
    ScopeRuleSeed, SeedText, UnreadRecord,
};
use crate::domain::decode::concepts::batch_decode::interface::{
    BatchDecodeServicePort, SlotDecodeServicePort as _,
};
use crate::domain::decode::concepts::batch_decode::types::FileOutcomes;
use crate::domain::decode::types::DecodedAnswer;
use crate::domain::route::concepts::engine_plan::interface::{
    EnginePlanServicePort, LanguagePlanServicePort as _,
};
use crate::domain::route::concepts::engine_plan::types::{
    NotesRequirement, OwnedRuleGroup, PreparedLanguage, RouteFileLength, RoutedShards,
    RoutingPolicy, SelectedRuleFiles, SlotExecutionPlan,
};
use crate::domain::route::interface::RouteServicePort;
use crate::domain::route::types::FilePathIndex;
use crate::domain::route::types::HostRelations;
use crate::domain::route::types::{ByteLength, FileIndex, OverlayEntry, Shard, ShardBudget};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BuildIdentityLookup, CachePersistence, Kept, KeptEntry, KeptKey, KeptRecord, KeptScope,
    ScopeIndex,
};
use crate::outbound::corpus::constants::MAX_READ_FILE_BYTES;
use crate::outbound::corpus::errors::CorpusError;
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{
    ClosedInventory, ConsultedAncestor, CorpusEntry, CorpusInput, CorpusInventory, CorpusListing,
    DiskMode, FileExecutable, FileOrigin, FileStat, FileVersion, OwnedCorpusEntry, ReadFailure,
    RepositorySource, RequestRoot, RootState, Stamp, StampedEntry,
};
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{LoadGroup, LoadGroups, LoadPack, LoadRule};
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use crate::outbound::path_globs::types::SelectedGlobPaths;
use crate::outbound::path_globs::types::{Glob, SortedPaths};
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::interface::RefusalOutboundPort;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::errors::SchedulerError;
use crate::outbound::scheduler::interface::{
    OwnerRunServicePort as _, SchedulerOutboundPort, SpreadRunServicePort as _,
    WorkersRunServicePort as _,
};
use crate::outbound::scheduler::types::ScheduledJobs;
use crate::outbound::scheduler::types::{JobCount, JobNumber, SelectedScheduler};
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use crate::outbound::session_report::types::{
    FormattedSessionReport, RoundTally, SessionFailureReason,
};
use core::ops::Deref;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_engine::answers::types::{AbsentWord, RowKeeping};
use ryo_engine::cross_file::errors::CrossFileError;
use ryo_engine::cross_file::interface::{
    CrossFileServicePort, CrossFileSessionServicePort as _, PopulationReachServicePort as _,
    ProjectSessionServicePort as _,
};
use ryo_engine::cross_file::types::{
    ClosedPopulations, ClosedRule, CrossFileAnswer, CrossFileAnswers, CrossFileRequest,
    CrossFileRun, Handover, Handovers, ProjectAuthority, ProjectInputs, ProjectRoot, RequestFile,
    TransferVocabulary,
};
use ryo_engine::scan::errors::ScanError;
use ryo_engine::scan::interface::{
    ScanPreparationServicePort as _, ScanServicePort, ScanSessionServicePort as _,
    ScanWorkersServicePort as ScanWorkers, WorkerStateServicePort as _,
};
use ryo_engine::scan::types::{
    EnabledRules, ExecutablePermission as EngineExecutable, FileAnswers,
    FileBytes as EngineFileBytes, FileLanguage, FileRead, InputReadFailure, JobRules, ManifestRole,
    OpenCounters, ProjectNotes, RequestPlace, RuleAnswer, RuleOutcome, ScanBinding, ScanCounters,
    ScanFile, ScanInputs, ScanLanguage, ScanLoad, ScanTarget, ScanVocabulary, SelectionNumber,
};
use ryo_engine::screen::types::ScreenRequirements;
use ryo_language::author::types::{
    DependencyFingerprint, EntryObservation, FilePath, ObservedEntryState, PrimaryFileRole,
    ProjectDependency, ProjectDependencyState, ProjectInventoryCompleteness, RootPath, SourcePath,
    ToolMessage,
};
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::{LanguageNumber, ManifestReading};
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::{Coverage, LanguageNaming};
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleRole;
use ryo_programs::load::types::{
    LinkedLanguage, LoadedRules, ProgramAbsentWordView, ProgramBasesView, ProgramSymbolsView,
    Programs, RefusedRule,
};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{
    NameRef, Provenance, Relation, RelationLookup, RelationNotes, RowScope,
};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::interface::DescriptionServicePort as _;
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::ryo_ql_syntax::schema::{CatalogIdentity, QueryModuleCatalog, RyoQlQuery};
use ryo_table::table::types::{Count, NameText};
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsStr;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::vec::{Drain, IntoIter};

/// Whether worker reads should compute per-file content digests for cross-file lazy verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DigestRecording {
    /// Compute and retain per-file content digests in parallel.
    Record,
    /// Skip content digesting when no cross-file rules are present.
    Skip,
}
/// Aggregated outcomes and worker handovers produced by parallel scan shards.
pub(super) struct ScanShardOutputs<A, H> {
    /// All per-file outcomes sorted by file index.
    pub(super) file_outcomes: Vec<FileOutcomes<A>>,
    /// Sealed worker handovers for cross-file evaluation.
    pub(super) handovers: Vec<H>,
    /// Worker-time read failures observed when reading deferred disk files.
    pub(super) read_failures: BTreeMap<FileIndex, HeldReadFailure>,
    /// Per-file content digests computed in parallel by workers for cross-file read verification.
    pub(super) file_digests: BTreeMap<FileIndex, ContentDigest>,
}

/// Compiled request-level and per-rule globs for one admitted slot.
pub(super) struct CompiledSlotGlobs<G> {
    /// Request-level include glob filter.
    pub(super) request: G,
    /// Per-rule include and exclude glob filters.
    pub(super) rules: Vec<RuleGlobs<G>>,
}
/// Unpacked inventory paths, walk unreadables, and stamped entries.
pub(super) struct ExtractedInventory {
    /// Base repository paths in walk or listed order.
    pub(super) paths: Vec<FilePath>,
    /// Files reported unread during inventory collection.
    pub(super) unread: Vec<Unread>,
    /// Stamped entries indexed by path.
    pub(super) entries: BTreeMap<FilePath, OwnedCorpusEntry>,
}
/// One pending slot awaiting `LoadOutboundPort::load` paired with its session cache key.
#[derive(Clone, Copy)]
pub(super) struct PendingAdmission {
    /// Zero-based index inside the pending slot slice.
    pub(super) pending_index: SlotIndex,
    /// Deterministic admission cache key.
    pub(super) cache_key: DigestKey,
}
/// Outcomes and handovers of a completed parallel scan.
type WorkerScans<C> =
    ScanShardOutputs<CrossAnswers<C>, Handover<<C as CrossFileServicePort>::Store>>;
/// Answer table for one cross-file execution service.
type CrossAnswers<C> = <<C as CrossFileServicePort>::Store as WorkerTablesServicePort>::Answers;

/// Per-language source-word classifier reader for `ScanWorkersServicePort::Preparation`.
pub(super) struct SourceWordsReader<W>(Option<Arc<W>>);

impl<W> From<Option<Arc<W>>> for SourceWordsReader<W> {
    fn from(walk: Option<Arc<W>>) -> Self {
        Self(walk)
    }
}

impl<W> SourceWordsServicePort for SourceWordsReader<W>
where
    W: WalkEngineServicePort,
{
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        if let Some(walk) = &self.0 {
            walk.classify_source_words(texts, out);
        } else {
            for (_, slot) in texts.iter().zip(out.iter_mut()) {
                *slot = WordForm::NotIdentifier;
            }
        }
    }
}

/// Pair of request slot index and its computed query answer or error.
struct SlotAnswer {
    /// Original request slot index.
    slot: ScopeIndex,
    /// Completed report or pipeline error.
    answer: Result<PipelineReport, PipelineError>,
}

/// Output of steps 2 through 8 returned from `SchedulerOutboundPort::on_owner`.
struct RunnableBatchOutput<E2> {
    /// Answers for every runnable slot.
    answers: Vec<SlotAnswer>,
    /// Aggregated scan and admission counters.
    counters: BatchCounters,
    /// Outcome of the optional pre-publish gate check.
    publish_gate: Result<(), E2>,
}

/// Result of resolving cached admissions and loading missing rule groups.
struct LoadedPendingGroups {
    /// Resident programs per pending slot index.
    loaded: Vec<Option<LoadedGroupState>>,
    /// Load-time refusals keyed by pending slot index.
    refusals: BTreeMap<SlotIndex, PipelineError>,
}

/// Final ordered results and successful report count produced by step 9.
struct FinalizedBatch {
    /// Results in original request order.
    results: Vec<Result<PipelineReport, PipelineError>>,
    /// Count of successful reports.
    ok_reports: Count,
}

/// Maps prepared language metadata into [`ScopeLanguageSeed`] values for key derivation.
fn language_seeds_from(prepared: &[PreparedLanguage]) -> Vec<ScopeLanguageSeed> {
    prepared
        .iter()
        .map(|lang| ScopeLanguageSeed {
            name: SeedText::from(lang.name.as_ref()),
            build: SeedText::from(lang.build.as_ref()),
            configuration: SeedText::from(lang.config.0.as_ref()),
        })
        .collect()
}

/// Borrowed slot inputs bundled for [`SlotProjectReader::run_scan_shards`].
struct ScanShardContext<'a, G> {
    /// Admitted slot under execution.
    slot: &'a AdmittedSlot<G>,
    /// Loaded programs and screen requirements.
    loaded: &'a LoadedGroupState,
    /// Slot execution plan.
    plan: &'a SlotExecutionPlan,
    /// Prepared linked languages.
    prepared_languages: &'a [PreparedLanguage],
    /// Assigned language per slot file.
    file_languages: &'a [FileLanguage],
    /// Languages requiring project notes or manifests.
    closed_project_needs: &'a ClosedProjectNeeds,
}

/// Borrowed slot inputs bundled for [`SlotProjectReader::run_cross_file`].
struct CrossFileContext<'a, G> {
    /// Admitted slot under execution.
    slot: &'a AdmittedSlot<G>,
    /// Loaded shared programs.
    programs: &'a Programs,
    /// Slot execution plan.
    plan: &'a SlotExecutionPlan,
    /// Project authority selector.
    project_authority: ProjectAuthority<'a>,
    /// Validated project root status.
    root_check: &'a ProjectRoot,
    /// Deduplicated cross-file request groups.
    cf_groups: &'a [CrossFileGroup],
    /// Per-file read failures recorded during scanning.
    read_failures: &'a BTreeMap<FileIndex, HeldReadFailure>,
}

/// Pure helper choosing whether deferred disk reads must compute content digests.
const fn digest_recording_for(plan: &SlotExecutionPlan) -> DigestRecording {
    if plan.closed_rules.is_empty() {
        DigestRecording::Skip
    } else {
        DigestRecording::Record
    }
}

/// Pure helper extracting a worker read failure from a completed deferred disk read.
fn on_disk_read_failure(
    file_index: FileIndex,
    on_disk: OnDiskReadOutcome,
) -> Option<WorkerReadFailure> {
    match on_disk {
        OnDiskReadOutcome::Failed(failure) => Some(WorkerReadFailure {
            file_index,
            failure,
        }),
        OnDiskReadOutcome::NotNeeded | OnDiskReadOutcome::Read(_) => None,
    }
}

/// Pure helper computing a worker's memory share from the active worker count.
fn worker_share_for(active_workers: JobCount) -> WorkerShare {
    WorkerShare(Count::from(
        usize::try_from(u32::from(active_workers))
            .unwrap_or(1_usize)
            .max(1_usize),
    ))
}

/// Pure helper updating the earliest worker scan failure by file index.
fn earliest_scan_failure(
    current: Option<WorkerScanFailure>,
    file_index: FileIndex,
    path: &FilePath,
    error: &ScanError,
) -> Option<WorkerScanFailure> {
    if current
        .as_ref()
        .is_none_or(|prev| file_index < prev.file_index)
    {
        Some(WorkerScanFailure {
            file_index,
            reason: Message::from(format!("scan failed for `{}`: {error}", path.as_ref())),
        })
    } else {
        current
    }
}

/// Records one prepared file's read count and optional digest into worker accumulators.
fn record_prepared_read(state: &mut WorkerBatchState, prepared: &mut PreparedFileScan<'_>) {
    state.reads = Count::from(usize::from(state.reads).saturating_add(usize::from(prepared.reads)));
    state.file_digests.extend(prepared.digest.take());
}

/// Records one scanned file's outcome into worker accumulators without any trait bounds.
fn record_scan_status<A>(
    state: &mut WorkerBatchState,
    per_file_outcomes: &mut Vec<FileOutcomes<A>>,
    file_answers: &mut FileAnswers<A>,
    file_index: FileIndex,
    path: &FilePath,
    status: Result<(), ScanError>,
) {
    match status {
        Err(error) => {
            file_answers.rules.clear();
            state.scan_failure =
                earliest_scan_failure(state.scan_failure.take(), file_index, path, &error);
        }
        Ok(()) => per_file_outcomes.extend(take_sparse_outcomes(
            file_answers.rules.drain(..),
            file_index,
        )),
    }
}

/// Classification of a file relative to the giant-file concurrency threshold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileSizeClass {
    /// File is below the giant-file threshold and scans without acquiring a giant permit.
    Regular,
    /// File meets or exceeds the giant-file threshold and requires a concurrency permit.
    Giant,
}

/// Classifies `file_index` in `slot` against the giant-file concurrency threshold.
fn classify_file_size<G>(slot: &AdmittedSlot<G>, file_index: FileIndex) -> FileSizeClass {
    let giant = slot
        .files
        .get(usize::from(file_index))
        .is_some_and(|held| held_file_byte_length(held).0 >= GIANT_FILE_BYTES);
    if giant {
        FileSizeClass::Giant
    } else {
        FileSizeClass::Regular
    }
}

/// Claimed deferred giant file paired with its RAII concurrency permit.
pub(super) struct DeferredGiantClaim<'a> {
    /// Slot file index to scan.
    pub(super) file_index: FileIndex,
    /// RAII permit released when scanning finishes or unwinds.
    pub(super) permit: GiantFilePermit<'a>,
}

/// RAII concurrency permit releasing one active giant-file slot and waking a waiter on drop.
pub(super) struct GiantFilePermit<'a> {
    /// Owning giant-file concurrency gate.
    gate: &'a MaxConcurrentGiantFiles,
}

impl Drop for GiantFilePermit<'_> {
    fn drop(&mut self) {
        let mut guard = self
            .gate
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        giant_state_release(&mut guard);
        self.gate.ready.notify_one();
    }
}

/// Filters out empty per-file rule answers with no partial diagnostics into sparse [`FileOutcomes`].
fn take_sparse_outcomes<A>(
    rules: Drain<'_, RuleOutcome<A>>,
    file_index: FileIndex,
) -> Option<FileOutcomes<A>> {
    let outcomes: Vec<_> = rules
        .filter(|outcome| {
            !matches!(&outcome.answer, RuleAnswer::Empty { partial } if partial.is_empty())
        })
        .collect();
    if outcomes.is_empty() {
        None
    } else {
        Some(FileOutcomes {
            file_index: Count::from(usize::from(file_index)),
            outcomes,
        })
    }
}

/// Assembles one [`ScanFile`] from an admitted slot entry and its resolved disk read outcome.
fn build_scan_file<'a, G>(
    file_index: FileIndex,
    prepared: &'a PreparedFileScan<'a>,
    slot: &'a AdmittedSlot<G>,
) -> ScanFile<'a> {
    let (file_read, effective_exec) = match &prepared.on_disk {
        OnDiskReadOutcome::Read(version) => {
            let exec = to_engine_executable(version.stamp.executable);
            (
                FileRead::Available {
                    bytes: EngineFileBytes::from(version.bytes.as_ref()),
                    executable: exec,
                },
                exec,
            )
        }
        OnDiskReadOutcome::Failed(failure) => {
            (failure_to_file_read(failure), prepared.held.executable)
        }
        OnDiskReadOutcome::NotNeeded => (held_file_read(prepared.held), prepared.held.executable),
    };
    ScanFile {
        file: FileId::from(u32::try_from(usize::from(file_index)).unwrap_or(u32::MAX)),
        path: SourcePath::from(prepared.held.path.as_ref()),
        language: prepared.file_lang,
        read: file_read,
        rules: prepared.enabled_rules,
        naming: match slot.listed.request.source_language {
            SourceLanguage::Recognized => LanguageNaming::Detected,
            SourceLanguage::Named(_) => LanguageNaming::Named,
        },
        project: prepared.notes,
        executable: Ok(effective_exec),
        root: &slot.listed.root,
    }
}

/// Owned per-file project population shared between `CrossFileServicePort` and `Scan`.
type SlotPopulation<S> = <S as ScanWorkers>::Project;

/// Result of attempting to enter the giant-file concurrency gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GiantPermit {
    /// Permit acquired; caller may scan immediately and must release when done.
    Acquired,
    /// Concurrency limit reached; file was deferred for later drain.
    Deferred,
}

/// Whether consulted project dependencies agreed across all cross-file groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DependencyConsistency {
    /// Every consulted path had consistent states and validated against live state.
    Consistent,
    /// At least one consulted path disagreed or failed live validation.
    Inconsistent,
}

/// Result of validating one consulted project dependency against overlays or live corpus state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DependencyMatch {
    /// Live corpus or overlay state matches the consulted dependency fingerprint/absence.
    Matches,
    /// Consulted dependency is missing, altered, or unvalidatable.
    Stale,
}

/// Completed cross-file execution output paired with extra listed inventory paths outside `slot.files`.
struct CrossFileRunOutput<A> {
    /// Cross-file answers, dependencies, and unread files returned by `CrossFileServicePort`.
    answers: CrossFileAnswers<A>,
    /// Extra `ClosedInventory::Listed` paths appended after `slot.files` for `FileId` decoding.
    extra_paths: Vec<FilePath>,
}

/// Resolved explicit project inventory files paired with extra paths outside `slot.files`.
struct ListedInventoryFiles<'r> {
    /// Extra paths outside `slot.files` assigned sequential `FileId`s.
    extra_paths: Vec<FilePath>,
    /// Explicit `RequestFile` slice when `ClosedInventory::Listed` is active.
    files: Option<Vec<RequestFile<'r>>>,
}

/// Aggregated cross-file rule answers, consulted dependencies, unread files, and extra inventory paths.
struct CrossFileEvidence<A> {
    /// Cross-file rule answers passed to batch decode.
    rules: Vec<CrossFileAnswer<A>>,
    /// Deduplicated consulted project dependencies validated on publish and warm hit.
    consulted: Vec<ProjectDependency>,
    /// Whether every consulted path had consistent states across all cross-file groups.
    consistency: DependencyConsistency,
    /// Project unread diagnostics emitted during closed cross-file collection.
    unread: Vec<Unread>,
    /// Extra `ClosedInventory::Listed` paths appended after `slot.files` for `FileId` decoding.
    extra_paths: Vec<FilePath>,
}

/// Prepared per-file scan inputs after resolving selection, project notes, and deferred disk read.
struct PreparedFileScan<'a> {
    /// Resolved on-disk read result (or `NotNeeded` for resident/failed files).
    on_disk: OnDiskReadOutcome,
    /// Borrowed held file record from the admitted slot.
    held: &'a HeldFile,
    /// Resolved file language classification.
    file_lang: FileLanguage,
    /// Enabled rule selection for this file.
    enabled_rules: EnabledRules<'a>,
    /// Project notes requirement for this file.
    notes: ProjectNotes,
    /// Number of physical disk reads performed when preparing this file.
    reads: Count,
    /// Optional content digest computed when closed cross-file verification is enabled.
    digest: Option<WorkerFileDigest>,
}

/// Initializes the session cache and defaults before the engine bindings are selected.
pub(super) struct PipelineService<I> {
    /// State retained for every round.
    state: QuerySession<I>,
}

/// Domain and engine services for a single batch runner.
pub(super) struct Execution<C, D> {
    /// File engines and linked languages.
    pub(super) core: C,
    /// Admission and routing.
    pub(super) domain: D,
}

/// Repository and scheduling context for a session.
pub(super) struct BatchRepository<S, R> {
    /// File sources and cache.
    pub(super) storage: S,
    /// Scheduler and diagnostics.
    pub(super) runtime: R,
}

/// The execution plan and its repository bindings.
pub(super) struct BatchBindings<E, R> {
    /// Execution services.
    pub(super) execution: E,
    /// Repository policy.
    pub(super) repository: R,
}

impl<I: Instruments> PipelineService<I> {
    /// Start a new bounded session independent of the execution backend.
    #[inline(never)]
    pub(super) fn new(
        row_keeping: RowKeeping,
        unclaimed_policy: UnclaimedPolicy,
        instruments: I,
    ) -> Self {
        Self {
            state: QuerySession {
                instruments,
                row_keeping,
                unclaimed_policy,
                session: SessionCache {
                    entries: Mutex::new(SessionCacheState::default()),
                },
            },
        }
    }
}
impl<I: Instruments> PipelineServicePort for PipelineService<I> {
    type Kit = I;
    fn into_session(self) -> QuerySession<I> {
        self.state
    }
}
impl<I: Instruments> QuerySession<I> {
    /// Measurement kit shared by all execution phases.
    fn instruments(&self) -> &I {
        &self.instruments
    }
    /// Shared cache.
    fn session(&self) -> &SessionCache {
        &self.session
    }
    /// Close the batch point after the session reporter has received its tally.
    fn finish(&self, batch_start: I::Start, total_requests: Count, ok_reports: Count) {
        let batch_point = PointName::from(QueryPoint::Query);
        self.instruments
            .outcome(batch_point, OutcomeName::from(QueryOutcome::EpochComplete));
        self.instruments.leave(
            batch_start,
            &[
                MeasurementCount {
                    name: CountName::from(QueryCount::RowsIn),
                    value: CountAmount::from(
                        u64::try_from(usize::from(total_requests)).unwrap_or(u64::MAX),
                    ),
                },
                MeasurementCount {
                    name: CountName::from(QueryCount::RowsOut),
                    value: CountAmount::from(
                        u64::try_from(usize::from(ok_reports)).unwrap_or(u64::MAX),
                    ),
                },
            ],
        );
    }
    /// Looks up a cached [`CachedProgramGroup`] entry in this session's LRU cache.
    fn session_cache_get(&self, key: DigestKey) -> Option<CachedProgramGroup> {
        let mut guard = self
            .session
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        session_state_get(&mut guard, key)
    }

    /// Inserts a loaded [`Programs`] and its shared [`ScreenRequirements`] into this session's cache.
    fn session_cache_put(
        &self,
        key: DigestKey,
        programs: Programs,
        requirements: Arc<ScreenRequirements>,
    ) {
        let mut guard = self
            .session
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        session_state_put(&mut guard, key, programs, requirements);
    }

    /// Resolves the effective duplicate-key retention policy for `request`.
    fn effective_row_keeping(&self, request: &CorpusQueryRequest) -> RowKeeping {
        match request.row_keeping {
            Some(override_policy) => override_policy,
            None => self.row_keeping,
        }
    }

    /// Resolves the effective unclaimed-file reporting policy for `request`.
    fn effective_unclaimed(&self, request: &CorpusQueryRequest) -> UnclaimedPolicy {
        match request.unclaimed {
            Some(override_policy) => override_policy,
            None => self.unclaimed_policy,
        }
    }
}

impl<I: Instruments, B: Send + Sync> PipelineServicePort for BatchReader<I, B> {
    type Kit = I;
    fn into_session(self) -> QuerySession<I> {
        self.pipeline
    }
}
/// Table types retained while a slot is executing.
pub(super) trait SlotTables {
    /// Per-file project data.
    type Population;
    /// Host relation rows.
    type Host;
}
impl<
    Cf,
    Sc,
    Lg,
    Ld,
    DiskCo,
    MemCo,
    Pg,
    OffSr,
    LineSr,
    NodeSr,
    Rf,
    RfFn,
    SeqSh,
    RaySh,
    I,
    Ad,
    Ac,
    Ki,
    Bd,
    Rt,
    Ep,
    Cat,
    ObsHost,
    DiscCa,
    MemCa,
    FileCa,
> SlotTables
    for BatchReader<
        I,
        BatchBindings<
            Execution<
                CorePipelineParts<Engines<Sc, Cf>, RuleSelection<Lg, Loading<Ld, Pg>>>,
                PipelineDomain<
                    PipelineAdmission<Ad, ScopeKeys<Arc<Ac>, Ki>>,
                    Planning<PipelineRouting<Rt, Ep>, PipelineAnswers<Cat, Bd>>,
                >,
            >,
            BatchRepository<
                SelectedStorage<
                    Inventory<Arc<SelectedCorpus<DiskCo, MemCo>>, ObsHost>,
                    SelectedCache<DiscCa, MemCa, FileCa>,
                >,
                SelectedRuntime<
                    Reporting<
                        SelectedSessionReport<OffSr, LineSr, NodeSr>,
                        SelectedRefusal<Rf, RfFn>,
                    >,
                    SelectedScheduler<SeqSh, RaySh>,
                >,
            >,
        >,
    >
where
    Cf: CrossFileServicePort<Instruments = I>,
    Sc: ScanServicePort<
            Instruments = I,
            Store = Cf::Store,
            Host = Rt::Host,
            Project = Cf::Population,
        >,
    Lg: LanguagePort<Instruments = I>,
    Ld: LoadOutboundPort,
    DiskCo: CorpusOutboundPort,
    MemCo: CorpusOutboundPort,
    Pg: PathGlobsOutboundPort,
    DiscCa: CacheOutboundPort,
    MemCa: CacheOutboundPort,
    FileCa: CacheOutboundPort,
    OffSr: SessionReportOutboundPort,
    LineSr: SessionReportOutboundPort,
    NodeSr: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    RfFn: Fn(&RyoQlQuery, &[HostedRelation]) -> Refusal + Send + Sync,
    SeqSh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    RaySh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    I: Instruments,
    Ad: AdmitServicePort,
    Ac: AnswerCodecServicePort,
    Ki: KeyInputsServicePort,
    Bd: BatchDecodeServicePort<Kit = I>,
    Rt: RouteServicePort,
    Ep: EnginePlanServicePort,
    Cat: CatalogServicePort + Send + Sync,
    ObsHost: SlotObserverServicePort,
{
    type Population = SlotPopulation<Sc>;
    type Host = Rt::Host;
}

/// Per-session engine operations bound to the shared pipeline.
pub(super) struct BatchReader<I, B> {
    /// Session shared across batches.
    pub(super) pipeline: QuerySession<I>,
    /// Caller-selected operations.
    pub(super) bindings: B,
}

/// Binary-searches sorted `slot_files` for `target` without creating a closure inside a generic impl.
fn find_held_file_index(slot_files: &[HeldFile], target: SourcePath<'_>) -> Option<FileIndex> {
    match slot_files.binary_search_by(|held| held.path.as_ref().cmp(target.as_ref())) {
        Ok(idx) => Some(FileIndex::from(idx)),
        Err(_) => None,
    }
}

/// Builds a `FilePath -> FileId` index for host relation table resolution.
fn build_path_index(paths: &[FilePath]) -> BTreeMap<FilePath, FileId> {
    let mut path_index = BTreeMap::new();
    for (idx, path) in paths.iter().enumerate() {
        let _prev = path_index.insert(
            path.clone(),
            FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
        );
    }
    path_index
}

/// Sorts per-file scan outcomes by [`FileIndex`] without inheriting outer `execution generics`.
fn sort_file_outcomes_by_index<A>(outcomes: &mut [FileOutcomes<A>]) {
    outcomes.sort_by_key(|entry| entry.file_index);
}

/// Builds per-group cross-file [`RequestFile`] slices respecting any `ClosedInventory::Listed` filter.
fn build_cross_file_group_files<'r>(
    cf_groups: &[CrossFileGroup],
    slot_files: &[HeldFile],
    req_files: &[RequestFile<'r>],
    project_inventory: &[FilePath],
    inventory: &ClosedInventory,
) -> Vec<Vec<RequestFile<'r>>> {
    let restrict_to_listed = matches!(inventory, ClosedInventory::Listed(_));
    let mut group_file_vecs = Vec::with_capacity(cf_groups.len());
    for group in cf_groups {
        let mut files = Vec::with_capacity(group.files.len());
        for &idx in &group.files {
            let file_idx = usize::from(idx);
            if restrict_to_listed {
                let Some(held) = slot_files.get(file_idx) else {
                    continue;
                };
                if project_inventory.binary_search(&held.path).is_err() {
                    continue;
                }
            }
            if let Some(req_file) = req_files.get(file_idx) {
                files.push(req_file.clone());
            }
        }
        group_file_vecs.push(files);
    }
    group_file_vecs
}

/// Whether the worker should attempt a non-blocking deferred giant claim after finishing a regular file.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DeferredCheck {
    /// Do not probe the deferred queue before advancing the current shard.
    Idle,
    /// Attempt one non-blocking deferred giant claim before pulling the next regular file.
    AfterRegular,
}

/// Mutable shard-drain and active-job cursor owned by one worker inside [`SlotProjectReader::run_single_worker`].
struct WorkerJobCursor<Start> {
    /// Active shard iterator currently being drained.
    current_shard: Option<IntoIter<FileIndex>>,
    /// Active job span and scanned-file counter for the current shard or drained giant file.
    active_job: Option<ActiveJobSpan<Start>>,
    /// Whether the previous regular file scan should be followed by one non-blocking deferred probe.
    deferred_check: DeferredCheck,
}

/// Active `query.query.job` span token and processed file count.
struct ActiveJobSpan<Start> {
    /// Span token returned by `Instruments::enter`.
    start: Start,
    /// Number of files scanned within this span.
    files: Count,
}

/// One scheduled file scan paired with any RAII giant-file concurrency permit guarding it.
struct ScheduledFileScan<'a> {
    /// Target file index within the admitted slot.
    file_index: FileIndex,
    /// Giant-file permit dropped explicitly once the scan finishes or automatically on unwind.
    permit: Option<GiantFilePermit<'a>>,
}

/// Unified per-slot execution reader owning the narrow project observer and worker queues.
pub(super) struct SlotProjectReader<'a, B: SlotTables, O> {
    /// Owning pipeline service supplying scan, cross-file, routing, and decoding ports.
    service: &'a B,
    /// Narrow `FileProject` + `CrossFileSource` observer passed into `ryo_engine`.
    observer: O,
    /// Populated per-file project tables for this slot.
    population: Option<[B::Population; 1]>,
    /// Single-element host table slice bound to this slot's validated host relations.
    hosts: Option<[B::Host; 1]>,
    /// Shared shard work queue drained across parallel scan workers.
    shards: MaxScanShards,
    /// Synchronized concurrency gate for bounded giant-file admission.
    giant_gate: MaxConcurrentGiantFiles,
}

impl<'a, B: SlotTables, O> From<(&'a B, O)> for SlotProjectReader<'a, B, O> {
    fn from((service, observer): (&'a B, O)) -> Self {
        Self {
            service,
            observer,
            population: None,
            hosts: None,
            shards: MaxScanShards {
                queue: Mutex::new(VecDeque::new()),
            },
            giant_gate: MaxConcurrentGiantFiles {
                state: Mutex::new(GiantGateState::default()),
                ready: Condvar::new(),
                deferred: AtomicUsize::new(0_usize),
            },
        }
    }
}

/// Internal steps of the borrowed execution handle.
trait SlotWorkServicePort<Pg, I, Cf, Sc>
where
    Pg: PathGlobsOutboundPort,
    I: Instruments,
    Cf: CrossFileServicePort,
    Sc: ScanServicePort,
{
    /// Prepares per-file project tables, host tables, and the slot execution plan.
    fn plan_slot(
        &mut self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        loaded: &LoadedGroupState,
        project_authority: ProjectAuthority<'_>,
        root_check: ProjectRoot,
    ) -> SlotExecutionPlan;

    /// Collects per-language scan vocabularies once per slot.
    fn collect_scan_vocabs(&self) -> Vec<ScanVocabulary>;

    /// Collects cross-file unknown-reason transfer vocabularies for all linked languages.
    fn collect_transfer_vocab(&self) -> Vec<TransferVocabulary<'_>>;

    /// Fans routed scan shards across workers with bounded giant-file concurrency.
    fn run_scan_shards(
        &self,
        inputs: &ScanShardContext<'_, <Pg as PathGlobsOutboundPort>::Compiled>,
        routed: RoutedShards,
        counters: &mut BatchCounters,
    ) -> Result<WorkerScans<Cf>, PipelineError>;

    /// Pops the next scan shard from the shared work queue.
    fn pop_next_shard(&self) -> Option<Shard>;

    /// Attempts to enter the giant-file concurrency gate or defers `file_index`.
    fn enter_or_defer_giant(
        &self,
        file_index: FileIndex,
        limit: Count,
    ) -> Option<GiantFilePermit<'_>>;

    /// Non-blocking attempt to claim one deferred giant file when permits are available.
    fn try_take_deferred_giant(&self, limit: Count) -> Option<DeferredGiantClaim<'_>>;

    /// Blocks until either a deferred giant file can be claimed or the deferred queue empties.
    fn wait_take_deferred_giant(&self, limit: Count) -> Option<DeferredGiantClaim<'_>>;

    /// Prepares one file's scan metadata and performs any deferred on-disk read.
    fn prepare_scan_file<'a>(
        &self,
        inputs: &'a ScanShardContext<'a, <Pg as PathGlobsOutboundPort>::Compiled>,
        routed: &'a RoutedShards,
        file_index: FileIndex,
        record_digest: DigestRecording,
    ) -> Option<PreparedFileScan<'a>>;

    /// Opens a worker-local cross-file handover bound to `loaded`'s program symbols.
    fn open_worker_handover(
        &self,
        loaded: &LoadedGroupState,
        transfer_vocab: &[TransferVocabulary<'_>],
    ) -> Handover<<Cf as CrossFileServicePort>::Store>;

    /// Polls the next scheduled file scan from the shard queue or deferred giant-file queue.
    fn next_scheduled_scan<'a>(
        &'a self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        giant_limit: Count,
        cursor: &mut WorkerJobCursor<<I as Instruments>::Start>,
    ) -> Option<ScheduledFileScan<'a>>;

    /// Runs one worker's shard queue and deferred giant-file drain loops without inner closures.
    fn run_single_worker<'p>(
        &self,
        inputs: &ScanShardContext<'_, <Pg as PathGlobsOutboundPort>::Compiled>,
        routed: &RoutedShards,
        shared: &<Sc as ScanWorkers>::Shared<'p>,
        transfer_vocab: &[TransferVocabulary<'_>],
        active_workers: JobCount,
    ) -> ShardWorkerResult<<Cf as CrossFileServicePort>::Store>
    where
        Sc: 'p;

    /// Runs the parallel worker shard and giant-file drain loops over a prepared `SharedScan`.
    fn dispatch_scan_workers<'p>(
        &self,
        inputs: &ScanShardContext<'_, <Pg as PathGlobsOutboundPort>::Compiled>,
        routed: RoutedShards,
        shared: &<Sc as ScanWorkers>::Shared<'p>,
        counters: &mut BatchCounters,
    ) -> Result<WorkerScans<Cf>, PipelineError>
    where
        Sc: 'p;

    /// Enters one per-shard `query.query.job` span.
    fn enter_job_span(&self) -> <I as Instruments>::Start;

    /// Leaves one per-shard `query.query.job` span reporting `files` processed.
    fn leave_job_span(&self, start: <I as Instruments>::Start, files: Count);

    /// Leaves the `query.query.decode` span reporting emitted `row_count`.
    fn leave_decode_span(&self, start: <I as Instruments>::Start, row_count: Count);

    /// unread project diagnostics, and any extra listed project-inventory paths outside `slot.files`.
    fn run_cross_file(
        &self,
        ctx: &CrossFileContext<'_, <Pg as PathGlobsOutboundPort>::Compiled>,
        handovers: Vec<Handover<<Cf as CrossFileServicePort>::Store>>,
    ) -> Result<CrossFileRunOutput<CrossAnswers<Cf>>, PipelineError>;

    /// and recording disk observations for extra paths so warm-cache validation rechecks them.
    fn build_project_inventory_files<'r, G>(
        &self,
        slot: &'r AdmittedSlot<G>,
        req_files: &[RequestFile<'r>],
        canonical_inventory: &'r [FilePath],
    ) -> ListedInventoryFiles<'r>;

    /// Merges cross-file observations, consulted dependencies, and unread files into slot outputs.
    fn collect_cross_file_evidence<A>(
        &self,
        cf_output: Option<CrossFileRunOutput<A>>,
    ) -> CrossFileEvidence<A>;

    /// Decodes scan and cross-file answers and builds the finalized [`ExecutedSlotReport`].
    fn decode_and_finalize_slot(
        &self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        loaded: &LoadedGroupState,
        file_languages: &[FileLanguage],
        file_outcomes: &[FileOutcomes<CrossAnswers<Cf>>],
        read_failures: &mut BTreeMap<FileIndex, HeldReadFailure>,
        evidence: CrossFileEvidence<CrossAnswers<Cf>>,
    ) -> Result<ExecutedSlotReport, PipelineError>;
}

impl<
    Cf,
    Sc,
    Lg,
    Ld,
    DiskCo,
    MemCo,
    Pg,
    OffSr,
    LineSr,
    NodeSr,
    Rf,
    RfFn,
    SeqSh,
    RaySh,
    I,
    Ad,
    Ac,
    Ki,
    Bd,
    Rt,
    Ep,
    Cat,
    ObsHost,
    DiscCa,
    MemCa,
    FileCa,
    O: SlotObserverSessionServicePort,
> SlotWorkServicePort<Pg, I, Cf, Sc>
    for SlotProjectReader<
        '_,
        BatchReader<
            I,
            BatchBindings<
                Execution<
                    CorePipelineParts<Engines<Sc, Cf>, RuleSelection<Lg, Loading<Ld, Pg>>>,
                    PipelineDomain<
                        PipelineAdmission<Ad, ScopeKeys<Arc<Ac>, Ki>>,
                        Planning<PipelineRouting<Rt, Ep>, PipelineAnswers<Cat, Bd>>,
                    >,
                >,
                BatchRepository<
                    SelectedStorage<
                        Inventory<Arc<SelectedCorpus<DiskCo, MemCo>>, ObsHost>,
                        SelectedCache<DiscCa, MemCa, FileCa>,
                    >,
                    SelectedRuntime<
                        Reporting<
                            SelectedSessionReport<OffSr, LineSr, NodeSr>,
                            SelectedRefusal<Rf, RfFn>,
                        >,
                        SelectedScheduler<SeqSh, RaySh>,
                    >,
                >,
            >,
        >,
        O,
    >
where
    Cf: CrossFileServicePort<Instruments = I>,
    Sc: ScanServicePort<
            Instruments = I,
            Store = Cf::Store,
            Host = Rt::Host,
            Project = Cf::Population,
        >,
    Lg: LanguagePort<Instruments = I>,
    Ld: LoadOutboundPort,
    DiskCo: CorpusOutboundPort,
    MemCo: CorpusOutboundPort,
    Pg: PathGlobsOutboundPort,
    DiscCa: CacheOutboundPort,
    MemCa: CacheOutboundPort,
    FileCa: CacheOutboundPort,
    OffSr: SessionReportOutboundPort,
    LineSr: SessionReportOutboundPort,
    NodeSr: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    RfFn: Fn(&RyoQlQuery, &[HostedRelation]) -> Refusal + Send + Sync,
    SeqSh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    RaySh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    I: Instruments,
    Ad: AdmitServicePort,
    Ac: AnswerCodecServicePort,
    Ki: KeyInputsServicePort,
    Bd: BatchDecodeServicePort<Kit = I>,
    Rt: RouteServicePort,
    Ep: EnginePlanServicePort,
    Cat: CatalogServicePort + Send + Sync,
    ObsHost: SlotObserverServicePort,
{
    /// Prepares per-file project tables, host tables, and the slot execution plan.
    fn plan_slot(
        &mut self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        loaded: &LoadedGroupState,
        project_authority: ProjectAuthority<'_>,
        root_check: ProjectRoot,
    ) -> SlotExecutionPlan {
        let rule_count = slot.specs.len();
        let slice_candidates = self
            .service
            .engine_plan()
            .slice_candidate_ordinals(Count::from(rule_count), &loaded.programs);
        let project_inventory = canonical_project_inventory(slot);
        let population = <Cf as CrossFileServicePort>::Project::from((
            self.service.cross_file(),
            &self.observer,
        ))
        .project_population(
            &loaded.programs,
            slice_candidates.as_slice(),
            ProjectInputs {
                root: &slot.listed.root,
                authority: project_authority,
                root_check,
                inventory: project_inventory.as_ref(),
                scope: &slot.listed.request.project_search_scope,
                given_inventory: &slot.listed.request.given_project_inventory,
            },
        );
        let mut project_reach = Vec::with_capacity(rule_count);
        for idx in 0_usize..rule_count {
            project_reach.push(
                population.per_file(RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX))),
            );
        }
        let plan = self.service.engine_plan().build_slot_plan_with_keeping(
            Count::from(rule_count),
            &loaded.programs,
            &project_reach,
            self.service
                .pipeline
                .effective_row_keeping(&slot.listed.request),
        );
        let path_index = build_path_index(slot.listed.paths.as_ref());
        self.hosts = Some([self.service.route().build_request_hosts(
            HostRelations(slot.listed.request.hosted.clone()),
            FilePathIndex(path_index),
        )]);
        self.population = Some([population]);
        plan
    }

    /// Collects per-language scan vocabularies once per slot.
    fn collect_scan_vocabs(&self) -> Vec<ScanVocabulary> {
        let connections = self.service.language().connections();
        let mut vocabs = Vec::with_capacity(connections.len());
        for conn in connections {
            let reg = conn.as_ref();
            vocabs.push(ScanVocabulary::from((
                &reg.identity.name,
                reg.walk.as_ref(),
                &self
                    .service
                    .bindings
                    .execution
                    .domain
                    .planning
                    .answers
                    .catalog_snapshot,
            )));
        }
        vocabs
    }

    /// Collects cross-file unknown-reason transfer vocabularies for all linked languages.
    fn collect_transfer_vocab(&self) -> Vec<TransferVocabulary<'_>> {
        let connections = self.service.language().connections();
        let mut vocabs = Vec::with_capacity(connections.len());
        for (idx, conn) in connections.iter().enumerate() {
            vocabs.push(TransferVocabulary {
                language: LanguageNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                reasons: conn.as_ref().walk.unknown_reasons(),
            });
        }
        vocabs
    }

    /// Fans routed scan shards across workers with bounded giant-file concurrency.
    fn run_scan_shards(
        &self,
        inputs: &ScanShardContext<'_, <Pg as PathGlobsOutboundPort>::Compiled>,
        routed: RoutedShards,
        counters: &mut BatchCounters,
    ) -> Result<WorkerScans<Cf>, PipelineError> {
        let lang_plan = <Ep as EnginePlanServicePort>::Languages::from((
            self.service.engine_plan(),
            self.service.language(),
        ));
        let screen_langs = lang_plan.build_screen_languages(inputs.prepared_languages);
        let scan_vocabs = self.collect_scan_vocabs();
        let mut source_words = Vec::with_capacity(scan_vocabs.len());
        for idx in 0_usize..scan_vocabs.len() {
            source_words.push(
                self.service
                    .build_source_words(SourceWordsLanguage::Language(LanguageNumber::from(
                        u32::try_from(idx).unwrap_or(u32::MAX),
                    ))),
            );
        }
        let fallback_words = self
            .service
            .build_source_words(SourceWordsLanguage::Fallback);
        let mut scan_languages = Vec::with_capacity(scan_vocabs.len());
        for ((vocabulary, prep), screen) in scan_vocabs
            .iter()
            .zip(inputs.prepared_languages.iter())
            .zip(screen_langs.iter())
        {
            scan_languages.push(ScanLanguage {
                vocabulary,
                linked: &prep.linked,
                screen,
            });
        }
        let notes_req = if inputs.closed_project_needs.notes_languages.is_empty()
            && inputs.closed_project_needs.manifest_languages.is_empty()
        {
            NotesRequirement::Unwanted
        } else {
            NotesRequirement::Wanted
        };
        let owned_targets = self.service.engine_plan().build_scan_targets(
            inputs.file_languages,
            &routed.selection_per_file,
            &routed.selections,
            notes_req,
        );
        let mut targets = Vec::with_capacity(owned_targets.len());
        for target in &owned_targets {
            targets.push(ScanTarget {
                language: target.language,
                bindings: target.bindings.as_slice(),
            });
        }
        let mut source_paths = Vec::with_capacity(inputs.slot.files.len());
        for file in &inputs.slot.files {
            source_paths.push(SourcePath::from(file.path.as_ref()));
        }
        let loads = [ScanLoad {
            programs: &inputs.loaded.programs,
            requirements: &inputs.loaded.requirements,
        }];
        let hosts = match self.hosts.as_ref() {
            Some(items) => items.as_slice(),
            None => &[][..],
        };
        let shared = <Sc as ScanWorkers>::Preparation::from((
            self.service.scan(),
            hosts,
            source_words.as_slice(),
            &fallback_words,
        ))
        .share(ScanInputs {
            loads: &loads,
            bindings: inputs.plan.scan_bindings.as_slice(),
            languages: scan_languages.as_slice(),
            targets: targets.as_slice(),
            paths: source_paths.as_slice(),
        });
        self.dispatch_scan_workers(inputs, routed, &shared, counters)
    }

    /// Pops the next scan shard from the shared work queue.
    fn pop_next_shard(&self) -> Option<Shard> {
        self.shards
            .queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
    }

    /// Attempts to enter the giant-file concurrency gate or defers `file_index`.
    fn enter_or_defer_giant(
        &self,
        file_index: FileIndex,
        limit: Count,
    ) -> Option<GiantFilePermit<'_>> {
        let mut guard = self
            .giant_gate
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if giant_state_try_enter(&mut guard, limit) == GiantPermit::Acquired {
            return Some(GiantFilePermit {
                gate: &self.giant_gate,
            });
        }
        giant_state_defer(&mut guard, file_index);
        let _prev = self
            .giant_gate
            .deferred
            .fetch_add(1_usize, Ordering::Release);
        self.giant_gate.ready.notify_one();
        None
    }

    /// Non-blocking attempt to claim one deferred giant file when permits are available.
    fn try_take_deferred_giant(&self, limit: Count) -> Option<DeferredGiantClaim<'_>> {
        if self.giant_gate.deferred.load(Ordering::Acquire) == 0_usize {
            return None;
        }
        let mut guard = self
            .giant_gate
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let next = giant_state_try_take(&mut guard, limit)?;
        let _prev = self
            .giant_gate
            .deferred
            .fetch_sub(1_usize, Ordering::AcqRel);
        if guard.deferred.is_empty() {
            self.giant_gate.ready.notify_all();
        }
        Some(DeferredGiantClaim {
            file_index: next,
            permit: GiantFilePermit {
                gate: &self.giant_gate,
            },
        })
    }

    /// Blocks until either a deferred giant file can be claimed or the deferred queue empties.
    fn wait_take_deferred_giant(&self, limit: Count) -> Option<DeferredGiantClaim<'_>> {
        let mut guard = self
            .giant_gate
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        loop {
            if guard.deferred.is_empty() {
                return None;
            }
            if let Some(file_index) = giant_state_try_take(&mut guard, limit) {
                let _prev = self
                    .giant_gate
                    .deferred
                    .fetch_sub(1_usize, Ordering::AcqRel);
                if guard.deferred.is_empty() {
                    self.giant_gate.ready.notify_all();
                }
                return Some(DeferredGiantClaim {
                    file_index,
                    permit: GiantFilePermit {
                        gate: &self.giant_gate,
                    },
                });
            }
            guard = self
                .giant_gate
                .ready
                .wait(guard)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Prepares one file's scan metadata and performs any deferred on-disk read.
    fn prepare_scan_file<'a>(
        &self,
        inputs: &'a ScanShardContext<'a, <Pg as PathGlobsOutboundPort>::Compiled>,
        routed: &'a RoutedShards,
        file_index: FileIndex,
        record_digest: DigestRecording,
    ) -> Option<PreparedFileScan<'a>> {
        let file_idx = usize::from(file_index);
        let held = inputs.slot.files.get(file_idx)?;
        let file_lang = inputs
            .file_languages
            .get(file_idx)
            .copied()
            .unwrap_or(FileLanguage::Unclaimed);
        let selection = match routed.selection_per_file.get(file_idx) {
            Some(&selected) => selected,
            None => SelectionNumber::from(0_u32),
        };
        let enabled = match routed
            .selections
            .get(usize::try_from(u32::from(selection)).unwrap_or(usize::MAX))
        {
            Some(items) => items.as_slice(),
            None => &[][..],
        };
        let notes =
            self.service
                .project_notes_for_file(file_lang, &held.path, inputs.closed_project_needs);
        let read = self.service.read_shard_file_on_disk(
            &inputs.slot.listed.root,
            held,
            file_index,
            record_digest,
        );
        Some(PreparedFileScan {
            on_disk: read.outcome,
            held,
            file_lang,
            enabled_rules: EnabledRules {
                selection,
                rules: enabled,
            },
            notes,
            reads: read.reads,
            digest: read.digest,
        })
    }

    /// Opens a worker-local cross-file handover bound to `loaded`'s program symbols.
    fn open_worker_handover(
        &self,
        loaded: &LoadedGroupState,
        transfer_vocab: &[TransferVocabulary<'_>],
    ) -> Handover<<Cf as CrossFileServicePort>::Store> {
        self.service.cross_file().handover(
            ProgramSymbolsView::from(&loaded.programs).0,
            AbsentWord::Known(ProgramAbsentWordView::from(&loaded.programs).0),
            transfer_vocab,
        )
    }

    /// Polls the next scheduled file scan from the shard queue or deferred giant-file queue.
    fn next_scheduled_scan<'a>(
        &'a self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        giant_limit: Count,
        cursor: &mut WorkerJobCursor<<I as Instruments>::Start>,
    ) -> Option<ScheduledFileScan<'a>> {
        loop {
            if cursor.deferred_check == DeferredCheck::AfterRegular {
                cursor.deferred_check = DeferredCheck::Idle;
                if let Some(claim) = self.try_take_deferred_giant(giant_limit) {
                    return Some(ScheduledFileScan {
                        file_index: claim.file_index,
                        permit: Some(claim.permit),
                    });
                }
            }
            if let Some(iter) = cursor.current_shard.as_mut() {
                for file_index in iter.by_ref() {
                    if classify_file_size(slot, file_index) == FileSizeClass::Giant {
                        if let Some(permit) = self.enter_or_defer_giant(file_index, giant_limit) {
                            return Some(ScheduledFileScan {
                                file_index,
                                permit: Some(permit),
                            });
                        }
                    } else {
                        cursor.deferred_check = DeferredCheck::AfterRegular;
                        return Some(ScheduledFileScan {
                            file_index,
                            permit: None,
                        });
                    }
                }
                cursor.current_shard = None;
                if let Some(job) = cursor.active_job.take() {
                    self.leave_job_span(job.start, job.files);
                }
                continue;
            }
            if let Some(batch_shard) = self.pop_next_shard() {
                cursor.active_job = Some(ActiveJobSpan {
                    start: self.enter_job_span(),
                    files: Count::from(0_usize),
                });
                cursor.current_shard = Some(batch_shard.files.into_iter());
                continue;
            }
            let claim = self.wait_take_deferred_giant(giant_limit)?;
            cursor.active_job = Some(ActiveJobSpan {
                start: self.enter_job_span(),
                files: Count::from(0_usize),
            });
            return Some(ScheduledFileScan {
                file_index: claim.file_index,
                permit: Some(claim.permit),
            });
        }
    }

    /// Runs one worker's shard queue and deferred giant-file drain loops without inner closures.
    fn run_single_worker<'p>(
        &self,
        inputs: &ScanShardContext<'_, <Pg as PathGlobsOutboundPort>::Compiled>,
        routed: &RoutedShards,
        shared: &<Sc as ScanWorkers>::Shared<'p>,
        transfer_vocab: &[TransferVocabulary<'_>],
        active_workers: JobCount,
    ) -> ShardWorkerResult<<Cf as CrossFileServicePort>::Store>
    where
        Sc: 'p,
    {
        let project_tables = match self.population.as_ref() {
            Some(items) => items.as_slice(),
            None => &[][..],
        };
        let giant_limit = Count::from(MAX_CONCURRENT_GIANT_FILES);
        let record_digest = digest_recording_for(inputs.plan);
        let mut scratch = self.service.scan().open(
            shared,
            worker_share_for(active_workers),
            JobRules(inputs.plan.all_places.as_slice()),
        );
        let open_counters = scratch.open_counters();
        let mut handover = self.open_worker_handover(inputs.loaded, transfer_vocab);
        let mut file_answers = FileAnswers::default();
        let mut state = WorkerBatchState::default();
        let mut per_file_outcomes = Vec::new();
        let mut cursor = WorkerJobCursor {
            current_shard: None,
            active_job: None,
            deferred_check: DeferredCheck::Idle,
        };

        while let Some(scheduled) = self.next_scheduled_scan(inputs.slot, giant_limit, &mut cursor)
        {
            let file_index = scheduled.file_index;
            if let Some(mut prepared) =
                self.prepare_scan_file(inputs, routed, file_index, record_digest)
            {
                record_prepared_read(&mut state, &mut prepared);
                let scan_file = build_scan_file(file_index, &prepared, inputs.slot);
                file_answers.rules.clear();
                let mut file_handover = self.service.cross_file().file(&mut handover);
                let scan_res = <Sc as ScanServicePort>::Session::from((
                    self.service.scan(),
                    project_tables,
                    &self.observer,
                    &mut file_handover,
                    &mut scratch,
                ))
                .scan(scan_file, &mut file_answers);
                drop(file_handover);
                state
                    .read_failures
                    .extend(on_disk_read_failure(file_index, prepared.on_disk));
                self.service
                    .engine_plan()
                    .accumulate_scan_counters(&mut state.counters, scan_res.counters);
                record_scan_status(
                    &mut state,
                    &mut per_file_outcomes,
                    &mut file_answers,
                    file_index,
                    &prepared.held.path,
                    scan_res.status,
                );
                if let Some(job) = cursor.active_job.as_mut() {
                    job.files = Count::from(usize::from(job.files).saturating_add(1_usize));
                }
            }
            drop(scheduled.permit);
            if cursor.current_shard.is_none()
                && cursor.deferred_check == DeferredCheck::Idle
                && let Some(job) = cursor.active_job.take()
            {
                self.leave_job_span(job.start, job.files);
            }
        }
        scratch.close();
        self.service.cross_file().receive(&mut handover);
        ShardWorkerResult {
            scan_failure: state.scan_failure,
            file_outcomes: per_file_outcomes,
            handover,
            counters: state.counters,
            open_counters,
            reads: state.reads,
            read_failures: state.read_failures,
            file_digests: state.file_digests,
        }
    }

    /// Runs the parallel worker shard and giant-file drain loops over a prepared `SharedScan`.
    fn dispatch_scan_workers<'p>(
        &self,
        inputs: &ScanShardContext<'_, <Pg as PathGlobsOutboundPort>::Compiled>,
        mut routed: RoutedShards,
        shared: &<Sc as ScanWorkers>::Shared<'p>,
        counters: &mut BatchCounters,
    ) -> Result<WorkerScans<Cf>, PipelineError>
    where
        Sc: 'p,
    {
        let shard_limit = JobCount::from(u32::try_from(routed.shards.len()).unwrap_or(u32::MAX));
        let transfer_vocab = self.collect_transfer_vocab();
        *self
            .shards
            .queue
            .lock()
            .unwrap_or_else(PoisonError::into_inner) =
            VecDeque::from(std::mem::take(&mut routed.shards));
        let run_worker = |_worker_num, active_workers| {
            self.run_single_worker(inputs, &routed, shared, &transfer_vocab, active_workers)
        };
        let spread_result = match &self.service.bindings.repository.runtime.scheduler {
            SelectedScheduler::Sequential(sched) => {
                <<SeqSh as Deref>::Target as SchedulerOutboundPort>::WorkersSession::from((
                    &**sched, run_worker,
                ))
                .spread_workers(shard_limit)
            }
            SelectedScheduler::Rayon(sched) => {
                <<RaySh as Deref>::Target as SchedulerOutboundPort>::WorkersSession::from((
                    &**sched, run_worker,
                ))
                .spread_workers(shard_limit)
            }
            SelectedScheduler::Unavailable(reason) => Err(SchedulerError::Unavailable {
                reason: reason.clone(),
            }),
        };
        let mut worker_results = match spread_result {
            Ok(spread) => spread.values,
            Err(err) => {
                return Err(PipelineError::Execution {
                    reason: Message::from(err.to_string()),
                });
            }
        };
        if let Some(first) = worker_results.first() {
            add_open_counters(counters, first.open_counters);
        }
        let mut failure: Option<WorkerScanFailure> = None;
        for worker in &mut worker_results {
            if let Some(candidate) = worker.scan_failure.take() {
                let replace = match &failure {
                    Some(prev) => candidate.file_index < prev.file_index,
                    None => true,
                };
                if replace {
                    failure = Some(candidate);
                }
            }
        }
        let (mut all_file_outcomes, mut handovers, mut read_failures, mut file_digests) = (
            Vec::new(),
            Vec::with_capacity(worker_results.len()),
            BTreeMap::new(),
            BTreeMap::new(),
        );
        for worker in worker_results {
            merge_scan_counters(counters, worker.counters);
            counters.reads =
                Count::from(usize::from(counters.reads).saturating_add(usize::from(worker.reads)));
            if failure.is_some() {
                continue;
            }
            for item in worker.read_failures {
                let _p = read_failures.insert(item.file_index, item.failure);
            }
            for digest in worker.file_digests {
                let _p = file_digests.insert(digest.file_index, digest.content);
            }
            all_file_outcomes.extend(worker.file_outcomes);
            handovers.push(worker.handover);
        }
        if let Some(failure) = failure {
            return Err(PipelineError::Execution {
                reason: failure.reason,
            });
        }
        sort_file_outcomes_by_index(&mut all_file_outcomes);
        Ok(ScanShardOutputs {
            file_outcomes: all_file_outcomes,
            handovers,
            read_failures,
            file_digests,
        })
    }

    /// Enters one per-shard `query.query.job` span.
    fn enter_job_span(&self) -> <I as Instruments>::Start {
        self.service
            .pipeline
            .instruments()
            .enter(PointName::from(QueryPoint::Job))
    }

    /// Leaves one per-shard `query.query.job` span reporting `files` processed.
    fn leave_job_span(&self, start: <I as Instruments>::Start, files: Count) {
        self.service.pipeline.instruments().leave(
            start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsIn),
                value: CountAmount::from(u64::try_from(usize::from(files)).unwrap_or(u64::MAX)),
            }],
        );
    }

    /// Leaves the `query.query.decode` span reporting emitted `row_count`.
    fn leave_decode_span(&self, start: <I as Instruments>::Start, row_count: Count) {
        self.service.pipeline.instruments().leave(
            start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsOut),
                value: CountAmount::from(u64::try_from(usize::from(row_count)).unwrap_or(u64::MAX)),
            }],
        );
    }

    /// Evaluates cross-file rules across all worker handovers, retaining rules, dependencies,
    /// unread project diagnostics, and any extra listed project-inventory paths outside `slot.files`.
    fn run_cross_file(
        &self,
        ctx: &CrossFileContext<'_, <Pg as PathGlobsOutboundPort>::Compiled>,
        handovers: Vec<Handover<<Cf as CrossFileServicePort>::Store>>,
    ) -> Result<CrossFileRunOutput<CrossAnswers<Cf>>, PipelineError> {
        let cf_start = self
            .service
            .pipeline
            .instruments()
            .enter(PointName::from(QueryPoint::CrossFile));
        let req_files = build_request_files(&ctx.slot.files, ctx.read_failures);
        let project_inventory = canonical_project_inventory(ctx.slot);
        let ListedInventoryFiles {
            extra_paths,
            files: listed_inv_files,
        } = self.build_project_inventory_files(ctx.slot, &req_files, project_inventory.as_ref());
        let inv_files_slice = listed_inv_files.as_deref().unwrap_or(req_files.as_slice());
        let group_file_vecs = build_cross_file_group_files(
            ctx.cf_groups,
            &ctx.slot.files,
            &req_files,
            project_inventory.as_ref(),
            &ctx.slot.listed.request.project_inputs.inventory,
        );
        let hosts = match self.hosts.as_ref() {
            Some(items) => items.as_slice(),
            None => &[][..],
        };
        let mut cf_requests = Vec::with_capacity(ctx.cf_groups.len());
        let mut total_rules = 0_usize;
        for (group, files_vec) in ctx.cf_groups.iter().zip(group_file_vecs.iter()) {
            total_rules = total_rules.saturating_add(group.rules.len());
            cf_requests.push(CrossFileRequest {
                inputs: ProjectInputs {
                    root: &ctx.slot.listed.root,
                    authority: ctx.project_authority,
                    root_check: ctx.root_check.clone(),
                    inventory: project_inventory.as_ref(),
                    scope: &ctx.slot.listed.request.project_search_scope,
                    given_inventory: &ctx.slot.listed.request.given_project_inventory,
                },
                rules: group.rules.as_slice(),
                programs: ctx.programs,
                request: group.place,
                inventory_files: inv_files_slice,
                files: files_vec.as_slice(),
                hosted: hosts,
                observe: &self.observer,
            });
        }
        let mut retained_populations = ClosedPopulations::default();
        let cf_res = <Cf as CrossFileServicePort>::Session::from((
            self.service.cross_file(),
            CrossFileRun {
                requests: cf_requests.as_slice(),
                bindings: ctx.plan.scan_bindings.as_slice(),
                registered_work: Count::from(total_rules),
            },
        ))
        .cross_file(Handovers(handovers), &mut retained_populations);
        self.service.pipeline.instruments().leave(cf_start, &[]);
        match cf_res {
            Ok(answers) => Ok(CrossFileRunOutput {
                answers,
                extra_paths,
            }),
            Err(CrossFileError::MemoryRead(message)) => Err(PipelineError::Io {
                what: Port::Memory,
                reason: ReadFailure::from(String::from(message)),
            }),
            Err(CrossFileError::WorkersFailed) => Err(PipelineError::Execution {
                reason: Message::from(CROSS_FILE_FAILED_MESSAGE),
            }),
        }
    }

    /// Builds [`RequestFile`] entries matching `ClosedInventory::Listed` in canonical sorted
    /// order, reusing existing `slot.files` `FileId`s, assigning non-colliding IDs to extra paths,
    /// and recording disk observations for extra paths so warm-cache validation rechecks them.
    fn build_project_inventory_files<'r, G>(
        &self,
        slot: &'r AdmittedSlot<G>,
        req_files: &[RequestFile<'r>],
        canonical_inventory: &'r [FilePath],
    ) -> ListedInventoryFiles<'r> {
        let ClosedInventory::Listed(_) = &slot.listed.request.project_inputs.inventory else {
            return ListedInventoryFiles {
                extra_paths: Vec::new(),
                files: None,
            };
        };
        let mut extra_paths = Vec::new();
        let mut out = Vec::with_capacity(canonical_inventory.len());
        for path in canonical_inventory {
            if let Some(idx) = find_held_file_index(&slot.files, SourcePath::from(path.as_ref()))
                && let Some(existing) = req_files.get(usize::from(idx))
            {
                out.push(existing.clone());
                continue;
            }
            let file_id = FileId::from(
                u32::try_from(slot.files.len().saturating_add(extra_paths.len()))
                    .unwrap_or(u32::MAX),
            );
            extra_paths.push(path.clone());
            if let Some(overlay) = slot.listed.overlays.get(path) {
                out.push(RequestFile::Read {
                    file: file_id,
                    path: SourcePath::from(path.as_ref()),
                    bytes: EngineFileBytes::from(overlay.source.as_ref().as_bytes()),
                });
            } else if slot.listed.disk_access == DiskAccess::Permitted {
                let path_ref = Path::new(path.as_ref());
                let observed = self
                    .service
                    .corpus_observe_entry(&slot.listed.root, path_ref);
                self.observer.record_entry(path_ref, observed);
                let entry = match observed {
                    ObservedEntryState::File => RequestFile::OnDisk {
                        file: file_id,
                        path: SourcePath::from(path.as_ref()),
                    },
                    ObservedEntryState::Missing => RequestFile::Absent {
                        file: file_id,
                        path: SourcePath::from(path.as_ref()),
                    },
                    ObservedEntryState::Directory | ObservedEntryState::Other => {
                        RequestFile::Unread {
                            file: file_id,
                            refused: Refused {
                                path: path.clone(),
                                reason: ToolMessage::from(NOT_A_FILE_MESSAGE.to_owned()),
                            },
                        }
                    }
                    ObservedEntryState::Unknown => RequestFile::Unread {
                        file: file_id,
                        refused: Refused {
                            path: path.clone(),
                            reason: ToolMessage::from(UNREADABLE_ENTRY_MESSAGE.to_owned()),
                        },
                    },
                };
                out.push(entry);
            } else {
                out.push(RequestFile::Absent {
                    file: file_id,
                    path: SourcePath::from(path.as_ref()),
                });
            }
        }
        ListedInventoryFiles {
            extra_paths,
            files: Some(out),
        }
    }

    /// Merges cross-file observations, consulted dependencies, and unread files into slot outputs.
    fn collect_cross_file_evidence<A>(
        &self,
        cf_output: Option<CrossFileRunOutput<A>>,
    ) -> CrossFileEvidence<A> {
        let Some(CrossFileRunOutput {
            answers: cf_answers,
            extra_paths,
        }) = cf_output
        else {
            return CrossFileEvidence {
                rules: Vec::new(),
                consulted: Vec::new(),
                consistency: DependencyConsistency::Consistent,
                unread: Vec::new(),
                extra_paths: Vec::new(),
            };
        };
        let mut consulted_map: BTreeMap<FilePath, ProjectDependencyState> = BTreeMap::new();
        let mut consistency = DependencyConsistency::Consistent;
        for dep_group in cf_answers.dependencies {
            for obs in dep_group.observed {
                self.observer
                    .record_entry(Path::new(obs.path.as_ref()), obs.state);
            }
            for dep in dep_group.consulted {
                if let Some(&prev) = consulted_map.get(&dep.path) {
                    if prev != dep.state {
                        consistency = DependencyConsistency::Inconsistent;
                    }
                } else {
                    let _prev = consulted_map.insert(dep.path, dep.state);
                }
            }
        }
        let mut unread = Vec::new();
        for req_unread in cf_answers.unread {
            for refused in req_unread.files {
                unread.push(Unread {
                    path: refused.path,
                    reason: ReadFailure::from(String::from(refused.reason)),
                });
            }
        }
        let mut consulted = Vec::with_capacity(consulted_map.len());
        for (path, state) in consulted_map {
            consulted.push(ProjectDependency { path, state });
        }
        CrossFileEvidence {
            rules: cf_answers.rules,
            consulted,
            consistency,
            unread,
            extra_paths,
        }
    }

    /// Decodes scan and cross-file answers and builds the finalized [`ExecutedSlotReport`].
    fn decode_and_finalize_slot(
        &self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        loaded: &LoadedGroupState,
        file_languages: &[FileLanguage],
        file_outcomes: &[FileOutcomes<CrossAnswers<Cf>>],
        read_failures: &mut BTreeMap<FileIndex, HeldReadFailure>,
        evidence: CrossFileEvidence<CrossAnswers<Cf>>,
    ) -> Result<ExecutedSlotReport, PipelineError> {
        let mut wrapped_failures = WorkerReadFailures(std::mem::take(read_failures));
        let finished_obs = self.observer.finish_entries(&mut wrapped_failures);
        *read_failures = wrapped_failures.0;
        let decode_start = self
            .service
            .pipeline
            .instruments()
            .enter(PointName::from(QueryPoint::Decode));
        let decode_session = <Bd as BatchDecodeServicePort>::Session::from((
            &self
                .service
                .bindings
                .execution
                .domain
                .planning
                .answers
                .batch_decode,
            file_outcomes,
            evidence.rules.as_slice(),
        ));
        let extended_paths: Vec<FilePath> = if evidence.extra_paths.is_empty() {
            Vec::new()
        } else {
            let mut combined = slot.listed.paths.as_ref().to_vec();
            combined.extend(evidence.extra_paths);
            combined
        };
        let decode_paths = if extended_paths.is_empty() {
            slot.listed.paths.as_ref()
        } else {
            extended_paths.as_slice()
        };
        let decoded =
            match decode_session.decode_slot_answers(decode_paths, &slot.specs, &loaded.programs) {
                Ok(ans) => ans,
                Err(refusal) => {
                    self.service.pipeline.instruments().leave(decode_start, &[]);
                    return Err(PipelineError::Execution {
                        reason: Message::from(refusal.0),
                    });
                }
            };
        let unread =
            self.service
                .collect_slot_unread(slot, &loaded.programs, file_languages, read_failures);
        let row_count = Count::from(decoded.rows.len());
        let mut report = PipelineReport { decoded, unread };
        merge_walk_unread(&mut report, &evidence.unread);
        self.leave_decode_span(decode_start, row_count);
        let mut consulted_consistency = evidence.consistency;
        if consulted_consistency == DependencyConsistency::Consistent {
            for dep in &evidence.consulted {
                if self
                    .service
                    .validate_consulted_dependency(dep, &slot.listed)
                    != DependencyMatch::Matches
                {
                    consulted_consistency = DependencyConsistency::Inconsistent;
                    break;
                }
            }
        }
        let eligibility = slot_publish_eligibility(
            &slot.files,
            read_failures,
            finished_obs.completeness,
            consulted_consistency,
        );
        Ok(ExecutedSlotReport {
            report,
            observed_entries: finished_obs.entries,
            consulted_dependencies: evidence.consulted,
            eligibility,
        })
    }
}

impl<
    Cf,
    Sc,
    Lg,
    Ld,
    DiskCo,
    MemCo,
    Pg,
    OffSr,
    LineSr,
    NodeSr,
    Rf,
    RfFn,
    SeqSh,
    RaySh,
    I,
    Ad,
    Ac,
    Ki,
    Bd,
    Rt,
    Ep,
    Cat,
    ObsHost,
    DiscCa,
    MemCa,
    FileCa,
    O: SlotObserverSessionServicePort,
> SlotProjectServicePort<Pg::Compiled>
    for SlotProjectReader<
        '_,
        BatchReader<
            I,
            BatchBindings<
                Execution<
                    CorePipelineParts<Engines<Sc, Cf>, RuleSelection<Lg, Loading<Ld, Pg>>>,
                    PipelineDomain<
                        PipelineAdmission<Ad, ScopeKeys<Arc<Ac>, Ki>>,
                        Planning<PipelineRouting<Rt, Ep>, PipelineAnswers<Cat, Bd>>,
                    >,
                >,
                BatchRepository<
                    SelectedStorage<
                        Inventory<Arc<SelectedCorpus<DiskCo, MemCo>>, ObsHost>,
                        SelectedCache<DiscCa, MemCa, FileCa>,
                    >,
                    SelectedRuntime<
                        Reporting<
                            SelectedSessionReport<OffSr, LineSr, NodeSr>,
                            SelectedRefusal<Rf, RfFn>,
                        >,
                        SelectedScheduler<SeqSh, RaySh>,
                    >,
                >,
            >,
        >,
        O,
    >
where
    Cf: CrossFileServicePort<Instruments = I>,
    Sc: ScanServicePort<
            Instruments = I,
            Store = Cf::Store,
            Host = Rt::Host,
            Project = Cf::Population,
        >,
    Lg: LanguagePort<Instruments = I>,
    Ld: LoadOutboundPort,
    DiskCo: CorpusOutboundPort,
    MemCo: CorpusOutboundPort,
    Pg: PathGlobsOutboundPort,
    DiscCa: CacheOutboundPort,
    MemCa: CacheOutboundPort,
    FileCa: CacheOutboundPort,
    OffSr: SessionReportOutboundPort,
    LineSr: SessionReportOutboundPort,
    NodeSr: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    RfFn: Fn(&RyoQlQuery, &[HostedRelation]) -> Refusal + Send + Sync,
    SeqSh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    RaySh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    I: Instruments,
    Ad: AdmitServicePort,
    Ac: AnswerCodecServicePort,
    Ki: KeyInputsServicePort,
    Bd: BatchDecodeServicePort<Kit = I>,
    Rt: RouteServicePort,
    Ep: EnginePlanServicePort,
    Cat: CatalogServicePort + Send + Sync,
    ObsHost: SlotObserverServicePort,
{
    fn execute_slot(
        &mut self,
        slot: &AdmittedSlot<Pg::Compiled>,
        loaded: &LoadedGroupState,
        prepared_languages: &[PreparedLanguage],
        counters: &mut BatchCounters,
    ) -> Result<ExecutedSlotReport, PipelineError> {
        let (rules, files) = (Count::from(slot.specs.len()), Count::from(slot.files.len()));
        bump_slot_counters(counters, rules, files);
        let selected_per_rule = self.service.select_rule_files(slot);
        let project_authority = resolve_project_authority(&slot.listed);
        let root_check = self.service.resolve_root_check(&slot.listed);
        let plan = self.plan_slot(slot, loaded, project_authority, root_check.clone());
        let GroupedCrossFileRequests {
            rule_requests,
            groups: cf_groups,
        } = group_cross_file_requests(&plan.closed_rules, &selected_per_rule, rules, files);
        let file_languages = self
            .service
            .classify_slot_languages(&slot.files, slot.source_language);
        let routed = self.service.route_slot_shards(
            slot,
            &selected_per_rule,
            &loaded.programs,
            plan.scan_bindings.as_slice(),
            &rule_requests,
        );
        let closed_project_needs = self
            .service
            .compute_closed_project_needs(&plan.closed_rules, &loaded.programs);
        self.observer.set_phase(SlotProjectPhase::Overlay);
        let mut shard_outputs = self.run_scan_shards(
            &ScanShardContext {
                slot,
                loaded,
                plan: &plan,
                prepared_languages,
                file_languages: &file_languages,
                closed_project_needs: &closed_project_needs,
            },
            routed,
            counters,
        )?;
        let cf_output = if cf_groups.is_empty() {
            shard_outputs.handovers.clear();
            None
        } else {
            self.observer.set_phase(SlotProjectPhase::Physical);
            self.observer
                .set_scanned_digests(ScannedDigests(std::mem::take(
                    &mut shard_outputs.file_digests,
                )));
            Some(self.run_cross_file(
                &CrossFileContext {
                    slot,
                    programs: &loaded.programs,
                    plan: &plan,
                    project_authority,
                    root_check: &root_check,
                    cf_groups: &cf_groups,
                    read_failures: &shard_outputs.read_failures,
                },
                std::mem::take(&mut shard_outputs.handovers),
            )?)
        };
        shard_outputs.file_digests.clear();
        let evidence = self.collect_cross_file_evidence(cf_output);
        self.decode_and_finalize_slot(
            slot,
            loaded,
            &file_languages,
            shard_outputs.file_outcomes.as_slice(),
            &mut shard_outputs.read_failures,
            evidence,
        )
    }
}

/// Active closed-rule project relation demand broken down into which languages actually need
/// per-file notes and which languages need manifest texts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ClosedProjectNeeds {
    /// Languages whose `project` engine supplies at least one `needs_notes` project relation
    /// requested by an active closed rule.
    pub(super) notes_languages: BTreeSet<LanguageNumber>,
    /// Languages whose `project` engine supplies at least one project relation requested by an
    /// active closed rule (gating manifest forwarding).
    pub(super) manifest_languages: BTreeSet<LanguageNumber>,
}

/// Increments slot-level batch counters for one admitted program slot.
fn bump_slot_counters(counters: &mut BatchCounters, rule_count: Count, file_count: Count) {
    counters.programs = Count::from(usize::from(counters.programs).saturating_add(1_usize));
    counters.bindings =
        Count::from(usize::from(counters.bindings).saturating_add(usize::from(rule_count)));
    counters.sources =
        Count::from(usize::from(counters.sources).saturating_add(usize::from(file_count)));
}

/// Canonical sorted file-index set identifying a shared cross-file request group.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct CrossFileFileSet(Vec<FileIndex>);

/// One cross-file request group sharing an identical sorted file-index selection.
struct CrossFileGroup {
    /// Sorted indices into the admitted slot's effective file list.
    files: Vec<FileIndex>,
    /// Closed rules evaluated over `files`.
    rules: Vec<ClosedRule>,
    /// Assigned [`RequestPlace`] connecting scan handovers to this cross-file request.
    place: RequestPlace,
}

/// Partitioned cross-file request assignments and deduplicated groups for one slot.
struct GroupedCrossFileRequests {
    /// Request assignment per rule ordinal in the slot.
    rule_requests: Vec<RequestPlace>,
    /// Deduplicated cross-file request groups.
    groups: Vec<CrossFileGroup>,
}

/// Mutable per-worker accumulator threaded across files scanned in one worker batch.
#[derive(Default)]
struct WorkerBatchState {
    /// Earliest failure seen by this worker in canonical file order.
    scan_failure: Option<WorkerScanFailure>,
    /// Accumulated per-worker scan counters.
    counters: ScanCounters,
    /// Number of physical on-disk reads performed by this worker.
    reads: Count,
    /// Worker-time read failures observed while reading deferred disk files.
    read_failures: Vec<WorkerReadFailure>,
    /// Per-file content digests computed in parallel by this worker when cross-file rules exist.
    file_digests: Vec<WorkerFileDigest>,
}

/// Pure LRU lookup on [`SessionCacheState`], promoting hits to MRU.
fn session_state_get(state: &mut SessionCacheState, key: DigestKey) -> Option<CachedProgramGroup> {
    let pos = state.entries.iter().position(|entry| entry.key == key)?;
    let entry = state.entries.remove(pos)?;
    let result = CachedProgramGroup {
        programs: entry.programs.clone(),
        requirements: Arc::clone(&entry.requirements),
    };
    state.entries.push_back(entry);
    Some(result)
}

/// Pure LRU insertion on [`SessionCacheState`], evicting the oldest entry past [`SESSION_CACHE`].
fn session_state_put(
    state: &mut SessionCacheState,
    key: DigestKey,
    programs: Programs,
    requirements: Arc<ScreenRequirements>,
) {
    state.entries.retain(|entry| entry.key != key);
    if state.entries.len() >= SESSION_CACHE {
        let _evicted = state.entries.pop_front();
    }
    state.entries.push_back(CachedAdmission {
        key,
        programs,
        requirements,
    });
}

/// Pure non-blocking permit acquisition on [`GiantGateState`].
fn giant_state_try_enter(state: &mut GiantGateState, limit: Count) -> GiantPermit {
    let active = usize::from(state.active);
    let max_active = usize::from(limit).max(1_usize);
    if active < max_active {
        state.active = Count::from(active.saturating_add(1_usize));
        GiantPermit::Acquired
    } else {
        GiantPermit::Deferred
    }
}

/// Pure giant-file deferral on [`GiantGateState`].
fn giant_state_defer(state: &mut GiantGateState, file_index: FileIndex) {
    state.deferred.push_back(file_index);
}

/// Pure permit-checked pop of one deferred giant file on [`GiantGateState`].
fn giant_state_try_take(state: &mut GiantGateState, limit: Count) -> Option<FileIndex> {
    let active = usize::from(state.active);
    let max_active = usize::from(limit).max(1_usize);
    if active < max_active
        && let Some(file_index) = state.deferred.pop_front()
    {
        state.active = Count::from(active.saturating_add(1_usize));
        Some(file_index)
    } else {
        None
    }
}

/// Pure permit release on [`GiantGateState`].
fn giant_state_release(state: &mut GiantGateState) {
    state.active = Count::from(usize::from(state.active).saturating_sub(1_usize));
}

#[cfg(test)]
pub(super) fn test_session_state_get(
    state: &mut SessionCacheState,
    key: DigestKey,
) -> Option<CachedProgramGroup> {
    session_state_get(state, key)
}

#[cfg(test)]
pub(super) fn test_session_state_put(
    state: &mut SessionCacheState,
    key: DigestKey,
    programs: Programs,
    requirements: Arc<ScreenRequirements>,
) {
    session_state_put(state, key, programs, requirements);
}

#[cfg(test)]
pub(super) fn test_giant_gate() -> MaxConcurrentGiantFiles {
    MaxConcurrentGiantFiles {
        state: Mutex::new(GiantGateState::default()),
        ready: Condvar::new(),
        deferred: AtomicUsize::new(0_usize),
    }
}

#[cfg(test)]
pub(super) fn test_giant_enter_or_defer(
    gate: &MaxConcurrentGiantFiles,
    file_index: FileIndex,
    limit: Count,
) -> Option<GiantFilePermit<'_>> {
    let mut guard = gate.state.lock().unwrap_or_else(PoisonError::into_inner);
    if giant_state_try_enter(&mut guard, limit) == GiantPermit::Acquired {
        return Some(GiantFilePermit { gate });
    }
    giant_state_defer(&mut guard, file_index);
    let _prev = gate.deferred.fetch_add(1_usize, Ordering::Release);
    gate.ready.notify_one();
    None
}

#[cfg(test)]
pub(super) fn test_giant_try_take_deferred(
    gate: &MaxConcurrentGiantFiles,
    limit: Count,
) -> Option<DeferredGiantClaim<'_>> {
    if gate.deferred.load(Ordering::Acquire) == 0_usize {
        return None;
    }
    let mut guard = gate.state.lock().unwrap_or_else(PoisonError::into_inner);
    let next = giant_state_try_take(&mut guard, limit)?;
    let _prev = gate.deferred.fetch_sub(1_usize, Ordering::AcqRel);
    if guard.deferred.is_empty() {
        gate.ready.notify_all();
    }
    Some(DeferredGiantClaim {
        file_index: next,
        permit: GiantFilePermit { gate },
    })
}

#[cfg(test)]
pub(super) fn test_giant_wait_take_deferred(
    gate: &MaxConcurrentGiantFiles,
    limit: Count,
) -> Option<DeferredGiantClaim<'_>> {
    let mut guard = gate.state.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        if guard.deferred.is_empty() {
            return None;
        }
        if let Some(file_index) = giant_state_try_take(&mut guard, limit) {
            let _prev = gate.deferred.fetch_sub(1_usize, Ordering::AcqRel);
            if guard.deferred.is_empty() {
                gate.ready.notify_all();
            }
            return Some(DeferredGiantClaim {
                file_index,
                permit: GiantFilePermit { gate },
            });
        }
        guard = gate
            .ready
            .wait(guard)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

/// Maps an outbound [`FileExecutable`] to its engine flag and cache tag.
const fn to_engine_executable(permission: FileExecutable) -> EngineExecutable {
    match permission {
        FileExecutable::PosixExecutable => EngineExecutable::Executable,
        FileExecutable::PosixNotExecutable
        | FileExecutable::Unknown
        | FileExecutable::Unsupported => EngineExecutable::NotExecutable,
    }
}

/// Converts an outbound [`FileExecutable`] to its cache-key discriminant tag.
const fn executable_tag(permission: FileExecutable) -> ExecutableFlagTag {
    match permission {
        FileExecutable::PosixNotExecutable => ExecutableFlagTag(0_u8),
        FileExecutable::PosixExecutable => ExecutableFlagTag(1_u8),
        FileExecutable::Unknown | FileExecutable::Unsupported => ExecutableFlagTag(2_u8),
    }
}

/// Maps an optional [`HeldReadFailure`] to its cache-key [`ReadStateTag`].
const fn read_state_tag(failure: Option<&HeldReadFailure>) -> ReadStateTag {
    match failure {
        None => ReadStateTag(0_u8),
        Some(HeldReadFailure {
            kind: ReadFailureKind::Missing,
            ..
        }) => ReadStateTag(1_u8),
        Some(HeldReadFailure {
            kind: ReadFailureKind::Unreadable,
            ..
        }) => ReadStateTag(2_u8),
        Some(HeldReadFailure {
            kind: ReadFailureKind::Unstable,
            ..
        }) => ReadStateTag(3_u8),
        Some(HeldReadFailure {
            kind: ReadFailureKind::TooLarge,
            ..
        }) => ReadStateTag(4_u8),
    }
}

/// Converts a [`CaseSource`] into a pure domain [`OverlayEntry`].
fn case_to_overlay(source: &CaseSource) -> OverlayEntry {
    OverlayEntry {
        overlay_path: source.path.clone(),
        source: source.text.clone(),
        permission: to_engine_executable(source.executable),
    }
}

/// Maps a pure [`AdmitError`] into a [`PipelineError`].
fn admit_to_pipeline_error(error: AdmitError) -> PipelineError {
    match error {
        AdmitError::DuplicateHostRelation { name } => PipelineError::DuplicateHostRelation { name },
        AdmitError::HostRowWidth {
            relation,
            row,
            expected,
            given,
        } => PipelineError::HostRowWidth {
            relation,
            row,
            expected,
            given,
        },
        AdmitError::HostCellKind {
            relation,
            row,
            column,
            expected,
        } => PipelineError::HostCellKind {
            relation,
            row,
            column,
            expected,
        },
        AdmitError::ObservationBindings { reason } => PipelineError::ObservationBindings {
            reason: Message::from(String::from(reason)),
        },
        AdmitError::SourceLanguage { name } => PipelineError::SourceLanguage { name },
    }
}

/// Extracts base paths, walk unreadables, and stamped entries from a [`CorpusInventory`].
fn extract_inventory(inventory: CorpusInventory) -> ExtractedInventory {
    let mut out_paths = Vec::new();
    let mut unread = Vec::new();
    let mut entries = BTreeMap::new();
    let items = match inventory {
        CorpusInventory::Listed { paths, overlay } => {
            out_paths.extend_from_slice(paths.as_ref());
            overlay
        }
        CorpusInventory::Walked(items) => items,
    };
    for item in items {
        match item {
            CorpusInput::Available(entry) => {
                let OwnedCorpusEntry::Stamped(stamped) = &entry;
                let path = stamped.path.clone();
                out_paths.push(path.clone());
                let _prev = entries.insert(path, entry);
            }
            CorpusInput::Unreadable { path, reason } => unread.push(Unread { path, reason }),
        }
    }
    ExtractedInventory {
        paths: out_paths,
        unread,
        entries,
    }
}

/// Merges walk unreadables into a completed report without duplicating existing entries,
/// keeping `report.unread` deterministically sorted by path.
fn merge_walk_unread(report: &mut PipelineReport, walk_unread: &[Unread]) {
    for entry in walk_unread {
        if !report.unread.contains(entry) {
            report.unread.push(entry.clone());
        }
    }
    report
        .unread
        .sort_by(|left, right| left.path.cmp(&right.path));
    report.unread.dedup();
}

#[cfg(test)]
pub(super) fn test_merge_walk_unread(report: &mut PipelineReport, walk_unread: &[Unread]) {
    merge_walk_unread(report, walk_unread);
}

/// Transfers accumulated [`BatchCounters`] into a [`RoundTally`].
fn apply_round_counters(tally: &mut RoundTally, counters: &BatchCounters) {
    tally.programs = counters.programs;
    tally.bindings = counters.bindings;
    tally.sources = counters.sources;
    tally.reads = counters.reads;
    tally.files = counters.files;
    tally.skipped = counters.skipped;
    tally.evaluated = counters.evaluated;
    tally.productive = counters.productive;
    tally.refused_files = counters.refused_files;
    tally.certified = counters.certified;
    tally.empty = counters.empty;
    tally.literal_positions = counters.literal_positions;
    tally.distinct_pairs = counters.distinct_pairs;
    tally.visit_projects = counters.visit_projects;
    tally.step_runs = counters.step_runs;
    tally.nodes_made = counters.nodes_made;
    tally.requirement_programs = counters.requirement_programs;
    tally.requirement_bindings = counters.requirement_bindings;
    tally.bound_proofs = counters.bound_proofs;
    for (reason, count) in &counters.cache_reasons {
        let prev = tally.reasons.get(reason).copied().unwrap_or_default();
        let _old = tally.reasons.insert(
            reason.clone(),
            Count::from(usize::from(prev).saturating_add(usize::from(*count))),
        );
    }
}

/// Merges one shard's [`ScanCounters`] into `counters`.
fn merge_scan_counters(counters: &mut BatchCounters, scan: ScanCounters) {
    counters.files =
        Count::from(usize::from(counters.files).saturating_add(usize::from(scan.files_lent)));
    counters.skipped = Count::from(
        usize::from(counters.skipped)
            .saturating_add(usize::try_from(u64::from(scan.skipped)).unwrap_or(usize::MAX)),
    );
    counters.evaluated = Count::from(
        usize::from(counters.evaluated)
            .saturating_add(usize::try_from(u64::from(scan.evaluated)).unwrap_or(usize::MAX)),
    );
    counters.productive = Count::from(
        usize::from(counters.productive)
            .saturating_add(usize::try_from(u64::from(scan.productive)).unwrap_or(usize::MAX)),
    );
    counters.refused_files = Count::from(
        usize::from(counters.refused_files)
            .saturating_add(usize::try_from(u64::from(scan.refused)).unwrap_or(usize::MAX)),
    );
    counters.certified = Count::from(
        usize::from(counters.certified)
            .saturating_add(usize::try_from(u64::from(scan.certified)).unwrap_or(usize::MAX)),
    );
    counters.empty = Count::from(
        usize::from(counters.empty)
            .saturating_add(usize::try_from(u64::from(scan.empty)).unwrap_or(usize::MAX)),
    );
    counters.literal_positions = Count::from(
        usize::from(counters.literal_positions).saturating_add(usize::from(scan.literal_positions)),
    );
    counters.distinct_pairs = Count::from(
        usize::from(counters.distinct_pairs).saturating_add(usize::from(scan.distinct_pairs)),
    );
    counters.visit_projects = Count::from(
        usize::from(counters.visit_projects).saturating_add(usize::from(scan.visit_projects)),
    );
    counters.step_runs = Count::from(
        usize::from(counters.step_runs)
            .saturating_add(usize::try_from(u64::from(scan.step_runs)).unwrap_or(usize::MAX)),
    );
    counters.nodes_made = Count::from(
        usize::from(counters.nodes_made)
            .saturating_add(usize::try_from(u64::from(scan.nodes_made)).unwrap_or(usize::MAX)),
    );
}

/// Resolves missing slots and records refusal reasons into `tally`.
fn finalize_batch_results(
    results: Vec<Option<Result<PipelineReport, PipelineError>>>,
    tally: &mut RoundTally,
) -> FinalizedBatch {
    let mut final_results = Vec::with_capacity(results.len());
    let mut refused_count = 0_usize;
    let mut ok_reports = 0_usize;
    for entry in results {
        let resolved = entry.unwrap_or_else(|| {
            Err(PipelineError::Execution {
                reason: Message::from(MISSING_RESULT_MESSAGE),
            })
        });
        match &resolved {
            Ok(_) => ok_reports = ok_reports.saturating_add(1_usize),
            Err(err) => {
                refused_count = refused_count.saturating_add(1_usize);
                let key = SessionFailureReason::from(err.to_string());
                let prev = tally.reasons.get(&key).copied().unwrap_or_default();
                let _old = tally
                    .reasons
                    .insert(key, Count::from(usize::from(prev).saturating_add(1_usize)));
            }
        }
        final_results.push(resolved);
    }
    tally.refused = Count::from(refused_count);
    FinalizedBatch {
        results: final_results,
        ok_reports: Count::from(ok_reports),
    }
}

/// Extracts [`AdmittedRuleSpec`] entries from `request` in rule-map order.
fn build_admitted_specs(request: &CorpusQueryRequest) -> Vec<AdmittedRuleSpec> {
    request
        .rules
        .iter()
        .map(|(id, named)| AdmittedRuleSpec {
            id: id.clone(),
            query: named.query.clone(),
            applicability: named.applicability,
            parameters: named.parameters.clone(),
            observations: named.observations.clone(),
            include_patterns: named
                .include
                .iter()
                .map(|glob| PatternSpelling::from(glob.as_ref()))
                .collect(),
            exclude_patterns: named
                .exclude
                .iter()
                .map(|glob| PatternSpelling::from(glob.as_ref()))
                .collect(),
        })
        .collect()
}

/// Orders missing admission entries in compatible-group first-occurrence order in `O(n)`.
fn order_missing_by_groups(
    groups: &[CompatibleGroup],
    missing_indices: &[PendingAdmission],
) -> Vec<PendingAdmission> {
    let by_pending: BTreeMap<SlotIndex, PendingAdmission> = missing_indices
        .iter()
        .copied()
        .map(|entry| (entry.pending_index, entry))
        .collect();
    let mut ordered = Vec::with_capacity(missing_indices.len());
    for group in groups {
        for &pending_idx in &group.slots {
            if let Some(&entry) = by_pending.get(&pending_idx) {
                ordered.push(entry);
            }
        }
    }
    ordered
}

/// Returns whether an observed post-read [`Stamp`] agrees with the admission-time entry stamp.
fn stamp_matches(entry: &OwnedCorpusEntry, observed: &Stamp) -> StampMatch {
    match entry {
        OwnedCorpusEntry::Stamped(expected) if expected.stamp != *observed => StampMatch::Changed,
        OwnedCorpusEntry::Stamped(_) => StampMatch::Matched,
    }
}

/// Extracts POSIX permission mode bits from a [`Stamp`], defaulting to `0` when unsupported.
const fn mode_bits_from_stamp(stamp: &Stamp) -> FileModeBits {
    match stamp.origin {
        #[cfg(any(unix, test))]
        FileOrigin::Disk {
            mode: DiskMode::Posix(bits),
            ..
        } => FileModeBits(bits.0),
        #[cfg(not(unix))]
        FileOrigin::Disk {
            mode: DiskMode::Unsupported,
            ..
        } => FileModeBits(0_u32),
        FileOrigin::Given => FileModeBits(0_u32),
    }
}

/// Classifies a [`CorpusError`] into a [`HeldReadFailure`] preserving failure kind and wording.
fn corpus_error_to_held_failure(err: CorpusError) -> HeldReadFailure {
    let (kind, reason) = match err {
        CorpusError::Missing { reason, .. } => {
            (ReadFailureKind::Missing, InputReadFailure::from(reason))
        }
        err @ CorpusError::Unreadable { .. } => (
            ReadFailureKind::Unreadable,
            InputReadFailure::from(err.to_string()),
        ),
        err @ CorpusError::Unstable { .. } => (
            ReadFailureKind::Unstable,
            InputReadFailure::from(err.to_string()),
        ),
        err @ CorpusError::TooLarge { .. } => (
            ReadFailureKind::TooLarge,
            InputReadFailure::from(err.to_string()),
        ),
    };
    HeldReadFailure { kind, reason }
}

/// Maps a [`HeldReadFailure`] into its corresponding [`FileRead`] failure variant.
fn failure_to_file_read(failure: &HeldReadFailure) -> FileRead<'_> {
    match failure.kind {
        ReadFailureKind::Missing => FileRead::Missing(&failure.reason),
        ReadFailureKind::Unreadable | ReadFailureKind::Unstable | ReadFailureKind::TooLarge => {
            FileRead::Unreadable(&failure.reason)
        }
    }
}

/// Maps a resident or failed [`HeldFile`] (non-`OnDisk`) to a [`FileRead`] view for scanning.
fn held_file_read(held: &HeldFile) -> FileRead<'_> {
    match (&held.source, &held.failure) {
        (HeldSource::Resident(bytes), _) => FileRead::Available {
            bytes: EngineFileBytes::from(bytes.0.as_slice()),
            executable: held.executable,
        },
        (_, Some(failure)) => failure_to_file_read(failure),
        (HeldSource::OnDisk { .. }, None) => {
            debug_assert!(
                false,
                "OnDisk HeldFile without admission failure must be read via read_shard_file_on_disk"
            );
            FileRead::Available {
                bytes: EngineFileBytes::from(&[][..]),
                executable: held.executable,
            }
        }
        (HeldSource::Unavailable, None) => FileRead::Available {
            bytes: EngineFileBytes::from(&[][..]),
            executable: held.executable,
        },
    }
}

/// Maps slot [`HeldFile`]s and worker-time read failures into [`RequestFile`] entries for cross-file evaluation.
fn build_request_files<'a>(
    files: &'a [HeldFile],
    worker_failures: &'a BTreeMap<FileIndex, HeldReadFailure>,
) -> Vec<RequestFile<'a>> {
    files
        .iter()
        .enumerate()
        .map(|(idx, held)| {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            let effective_failure = held
                .failure
                .as_ref()
                .or_else(|| worker_failures.get(&FileIndex::from(idx)));
            if let Some(failure) = effective_failure {
                return match failure.kind {
                    ReadFailureKind::Unreadable
                    | ReadFailureKind::Unstable
                    | ReadFailureKind::TooLarge => RequestFile::Unread {
                        file: file_id,
                        refused: Refused {
                            path: held.path.clone(),
                            reason: ToolMessage::from(String::from(failure.reason.clone())),
                        },
                    },
                    ReadFailureKind::Missing => RequestFile::Absent {
                        file: file_id,
                        path: SourcePath::from(held.path.as_ref()),
                    },
                };
            }
            match &held.source {
                HeldSource::Resident(bytes) => RequestFile::Read {
                    file: file_id,
                    path: SourcePath::from(held.path.as_ref()),
                    bytes: EngineFileBytes::from(bytes.0.as_slice()),
                },
                HeldSource::OnDisk { .. } => RequestFile::OnDisk {
                    file: file_id,
                    path: SourcePath::from(held.path.as_ref()),
                },
                HeldSource::Unavailable => RequestFile::Absent {
                    file: file_id,
                    path: SourcePath::from(held.path.as_ref()),
                },
            }
        })
        .collect()
}

/// Resolves [`ProjectAuthority`] from the slot's declared repository source while honoring
/// [`DiskAccess::GivenOnly`].
fn resolve_project_authority(listed: &ListedSlot) -> ProjectAuthority<'_> {
    if listed.disk_access == DiskAccess::GivenOnly {
        return ProjectAuthority::Given;
    }
    match &listed.request.project_inputs.repository {
        RepositorySource::Given => ProjectAuthority::Given,
        RepositorySource::Disk(dir) => ProjectAuthority::Disk(dir.as_path()),
        RepositorySource::FromCorpus => ProjectAuthority::Disk(listed.request.root.as_path()),
    }
}

/// Borrowed gated execution handle binding [`PipelineService`] and a pre-publish gate closure.
pub(super) struct CheckedPipelineReader<'a, B, G> {
    /// Owning pipeline service.
    service: &'a B,
    /// Pre-publish gate invoked before cache persistence.
    before_publish: G,
}

impl<'a, B, G> From<(&'a B, G)> for CheckedPipelineReader<'a, B, G> {
    fn from((service, before_publish): (&'a B, G)) -> Self {
        Self {
            service,
            before_publish,
        }
    }
}

/// Internal steps of the borrowed execution handle.
trait BatchWorkServicePort<E2> {
    /// Runs steps 2 through 8 on the scheduler's owner thread for the runnable subset.
    fn run_runnable_batch(self, listed_slots: Vec<ListedSlot>) -> RunnableBatchOutput<E2>;
}

impl<
    Cf,
    Sc,
    Lg,
    Ld,
    DiskCo,
    MemCo,
    Pg,
    OffSr,
    LineSr,
    NodeSr,
    Rf,
    RfFn,
    SeqSh,
    RaySh,
    I,
    Ad,
    Ac,
    Ki,
    Bd,
    Rt,
    Ep,
    Cat,
    ObsHost,
    DiscCa,
    MemCa,
    FileCa,
    G,
    E2,
> BatchWorkServicePort<E2>
    for CheckedPipelineReader<
        '_,
        BatchReader<
            I,
            BatchBindings<
                Execution<
                    CorePipelineParts<Engines<Sc, Cf>, RuleSelection<Lg, Loading<Ld, Pg>>>,
                    PipelineDomain<
                        PipelineAdmission<Ad, ScopeKeys<Arc<Ac>, Ki>>,
                        Planning<PipelineRouting<Rt, Ep>, PipelineAnswers<Cat, Bd>>,
                    >,
                >,
                BatchRepository<
                    SelectedStorage<
                        Inventory<Arc<SelectedCorpus<DiskCo, MemCo>>, ObsHost>,
                        SelectedCache<DiscCa, MemCa, FileCa>,
                    >,
                    SelectedRuntime<
                        Reporting<
                            SelectedSessionReport<OffSr, LineSr, NodeSr>,
                            SelectedRefusal<Rf, RfFn>,
                        >,
                        SelectedScheduler<SeqSh, RaySh>,
                    >,
                >,
            >,
        >,
        G,
    >
where
    Cf: CrossFileServicePort<Instruments = I>,
    Sc: ScanServicePort<
            Instruments = I,
            Store = Cf::Store,
            Host = Rt::Host,
            Project = Cf::Population,
        >,
    Lg: LanguagePort<Instruments = I>,
    Ld: LoadOutboundPort,
    DiskCo: CorpusOutboundPort,
    MemCo: CorpusOutboundPort,
    Pg: PathGlobsOutboundPort,
    DiscCa: CacheOutboundPort,
    MemCa: CacheOutboundPort,
    FileCa: CacheOutboundPort,
    OffSr: SessionReportOutboundPort,
    LineSr: SessionReportOutboundPort,
    NodeSr: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    RfFn: Fn(&RyoQlQuery, &[HostedRelation]) -> Refusal + Send + Sync,
    SeqSh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    RaySh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    I: Instruments,
    Ad: AdmitServicePort,
    Ac: AnswerCodecServicePort,
    Ki: KeyInputsServicePort,
    Bd: BatchDecodeServicePort<Kit = I>,
    Rt: RouteServicePort,
    Ep: EnginePlanServicePort,
    Cat: CatalogServicePort + Send + Sync,
    ObsHost: SlotObserverServicePort,
    G: FnOnce() -> Result<(), E2> + Send,
    E2: Send,
{
    /// Runs steps 2 through 8 on the scheduler's owner thread for the runnable subset.
    fn run_runnable_batch(self, listed_slots: Vec<ListedSlot>) -> RunnableBatchOutput<E2> {
        let lang_plan = <Ep as EnginePlanServicePort>::Languages::from((
            self.service.engine_plan(),
            self.service.language(),
        ));
        let prepared_languages = lang_plan.prepare_languages();
        let mut counters = BatchCounters::default();
        let mut answers = Vec::with_capacity(listed_slots.len());
        let mut admitted = Vec::with_capacity(listed_slots.len());
        for slot_data in listed_slots {
            let slot_idx = slot_data.slot;
            match self.service.admit_slot(slot_data, &prepared_languages) {
                Ok(ready) => admitted.push(ready),
                Err(err) => answers.push(SlotAnswer {
                    slot: slot_idx,
                    answer: Err(err),
                }),
            }
        }
        if admitted.is_empty() {
            return RunnableBatchOutput {
                answers,
                counters,
                publish_gate: (self.before_publish)(),
            };
        }
        let pending = self
            .service
            .lookup_kept_slots(admitted, &mut answers, &mut counters);
        if pending.is_empty() {
            return RunnableBatchOutput {
                answers,
                counters,
                publish_gate: (self.before_publish)(),
            };
        }
        let mut pending_entries = Vec::new();
        answers.extend(self.service.execute_pending_slots(
            &pending,
            &prepared_languages,
            &mut counters,
            &mut pending_entries,
        ));
        let publish_gate = (self.before_publish)();
        let keep_point = PointName::from(QueryPoint::Keep);
        let keep_start = self.service.pipeline.instruments().enter(keep_point);
        let published_count = if publish_gate.is_ok() && !pending_entries.is_empty() {
            let count = pending_entries.len();
            match self.service.cache_keep(&Kept {
                scopes: pending_entries,
            }) {
                Ok(()) => count,
                Err(err) => {
                    self.service
                        .pipeline
                        .instruments()
                        .outcome(keep_point, OutcomeName::from(QueryOutcome::Refused));
                    let key = SessionFailureReason::from(err.to_string());
                    let prev = counters
                        .cache_reasons
                        .get(&key)
                        .copied()
                        .unwrap_or_default();
                    let _old = counters
                        .cache_reasons
                        .insert(key, Count::from(usize::from(prev).saturating_add(1_usize)));
                    0_usize
                }
            }
        } else {
            if publish_gate.is_err() && !pending_entries.is_empty() {
                self.service
                    .pipeline
                    .instruments()
                    .outcome(keep_point, OutcomeName::from(QueryOutcome::Refused));
            }
            0_usize
        };
        self.service.pipeline.instruments().leave(
            keep_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsOut),
                value: CountAmount::from(u64::try_from(published_count).unwrap_or(u64::MAX)),
            }],
        );
        RunnableBatchOutput {
            answers,
            counters,
            publish_gate,
        }
    }
}

impl<
    Cf,
    Sc,
    Lg,
    Ld,
    DiskCo,
    MemCo,
    Pg,
    OffSr,
    LineSr,
    NodeSr,
    Rf,
    RfFn,
    SeqSh,
    RaySh,
    I,
    Ad,
    Ac,
    Ki,
    Bd,
    Rt,
    Ep,
    Cat,
    ObsHost,
    DiscCa,
    MemCa,
    FileCa,
    G,
    E2,
> CheckedPipelineServicePort<E2>
    for CheckedPipelineReader<
        '_,
        BatchReader<
            I,
            BatchBindings<
                Execution<
                    CorePipelineParts<Engines<Sc, Cf>, RuleSelection<Lg, Loading<Ld, Pg>>>,
                    PipelineDomain<
                        PipelineAdmission<Ad, ScopeKeys<Arc<Ac>, Ki>>,
                        Planning<PipelineRouting<Rt, Ep>, PipelineAnswers<Cat, Bd>>,
                    >,
                >,
                BatchRepository<
                    SelectedStorage<
                        Inventory<Arc<SelectedCorpus<DiskCo, MemCo>>, ObsHost>,
                        SelectedCache<DiscCa, MemCa, FileCa>,
                    >,
                    SelectedRuntime<
                        Reporting<
                            SelectedSessionReport<OffSr, LineSr, NodeSr>,
                            SelectedRefusal<Rf, RfFn>,
                        >,
                        SelectedScheduler<SeqSh, RaySh>,
                    >,
                >,
            >,
        >,
        G,
    >
where
    Cf: CrossFileServicePort<Instruments = I>,
    Sc: ScanServicePort<
            Instruments = I,
            Store = Cf::Store,
            Host = Rt::Host,
            Project = Cf::Population,
        >,
    Lg: LanguagePort<Instruments = I>,
    Ld: LoadOutboundPort,
    DiskCo: CorpusOutboundPort,
    MemCo: CorpusOutboundPort,
    Pg: PathGlobsOutboundPort,
    DiscCa: CacheOutboundPort,
    MemCa: CacheOutboundPort,
    FileCa: CacheOutboundPort,
    OffSr: SessionReportOutboundPort,
    LineSr: SessionReportOutboundPort,
    NodeSr: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    RfFn: Fn(&RyoQlQuery, &[HostedRelation]) -> Refusal + Send + Sync,
    SeqSh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    RaySh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    I: Instruments,
    Ad: AdmitServicePort,
    Ac: AnswerCodecServicePort,
    Ki: KeyInputsServicePort,
    Bd: BatchDecodeServicePort<Kit = I>,
    Rt: RouteServicePort,
    Ep: EnginePlanServicePort,
    Cat: CatalogServicePort + Send + Sync,
    ObsHost: SlotObserverServicePort,
    G: FnOnce() -> Result<(), E2> + Send,
    E2: Send,
{
    fn execute_checked(
        self,
        requests: CorpusQueryRequests,
    ) -> CheckedBatchResult<PipelineError, E2> {
        let requests = requests.0;
        let service = self.service;
        if requests.is_empty() {
            return CheckedBatchResult {
                results: Vec::new(),
                publish_gate: (self.before_publish)(),
                round_tally: RoundTally::default(),
            };
        }
        let batch_point = PointName::from(QueryPoint::Query);
        let batch_start = service.pipeline.instruments().enter(batch_point);
        let total_requests = requests.len();
        let mut total_input_rules = 0_usize;
        for req in &requests {
            total_input_rules = total_input_rules.saturating_add(req.rules.len());
        }
        let mut results: Vec<Option<Result<PipelineReport, PipelineError>>> =
            Vec::with_capacity(total_requests);
        results.resize_with(total_requests, Option::default);
        let listed_slots = service.collect_listed_slots(requests, &mut results);
        let mut tally = RoundTally {
            calls: Count::from(total_requests),
            requests: Count::from(total_input_rules),
            ..RoundTally::default()
        };
        let mut gate_result: Option<Result<(), E2>> = None;
        if listed_slots.is_empty() {
            gate_result = Some((self.before_publish)());
        } else {
            let run = move || self.run_runnable_batch(listed_slots);
            let owner_res = match &service.bindings.repository.runtime.scheduler {
                SelectedScheduler::Sequential(sched) => {
                    <<SeqSh as Deref>::Target as SchedulerOutboundPort>::OwnerSession::from((
                        &**sched, run,
                    ))
                    .on_owner()
                }
                SelectedScheduler::Rayon(sched) => {
                    <<RaySh as Deref>::Target as SchedulerOutboundPort>::OwnerSession::from((
                        &**sched, run,
                    ))
                    .on_owner()
                }
                SelectedScheduler::Unavailable(reason) => Err(SchedulerError::Unavailable {
                    reason: reason.clone(),
                }),
            };
            match owner_res {
                Ok(batch_output) => {
                    apply_round_counters(&mut tally, &batch_output.counters);
                    gate_result = Some(batch_output.publish_gate);
                    for item in batch_output.answers {
                        if let Some(cell) = results.get_mut(usize::from(item.slot)) {
                            *cell = Some(item.answer);
                        }
                    }
                }
                Err(sched_err) => {
                    let msg = Message::from(sched_err.to_string());
                    for cell in &mut results {
                        if cell.is_none() {
                            *cell = Some(Err(PipelineError::Execution {
                                reason: msg.clone(),
                            }));
                        }
                    }
                }
            }
        }
        let finalized = finalize_batch_results(results, &mut tally);
        service.session_round(&tally);
        service.pipeline.finish(
            batch_start,
            Count::from(total_requests),
            finalized.ok_reports,
        );
        CheckedBatchResult {
            results: finalized.results,
            publish_gate: gate_result.unwrap_or(Ok(())),
            round_tally: tally,
        }
    }
}

impl<
    W,
    Cf,
    Sc,
    Lg,
    Ld,
    DiskCo,
    MemCo,
    Pg,
    OffSr,
    LineSr,
    NodeSr,
    Rf,
    RfFn,
    SeqSh,
    RaySh,
    I,
    Ad,
    Ac,
    Ki,
    Bd,
    Rt,
    Ep,
    Cat,
    ObsHost,
    DiscCa,
    MemCa,
    FileCa,
> BatchServicePort
    for BatchReader<
        I,
        BatchBindings<
            Execution<
                CorePipelineParts<Engines<Sc, Cf>, RuleSelection<Lg, Loading<Ld, Pg>>>,
                PipelineDomain<
                    PipelineAdmission<Ad, ScopeKeys<Arc<Ac>, Ki>>,
                    Planning<PipelineRouting<Rt, Ep>, PipelineAnswers<Cat, Bd>>,
                >,
            >,
            BatchRepository<
                SelectedStorage<
                    Inventory<Arc<SelectedCorpus<DiskCo, MemCo>>, ObsHost>,
                    SelectedCache<DiscCa, MemCa, FileCa>,
                >,
                SelectedRuntime<
                    Reporting<
                        SelectedSessionReport<OffSr, LineSr, NodeSr>,
                        SelectedRefusal<Rf, RfFn>,
                    >,
                    SelectedScheduler<SeqSh, RaySh>,
                >,
            >,
        >,
    >
where
    Cf: CrossFileServicePort<Instruments = I>,
    Sc: ScanServicePort<
            Instruments = I,
            Store = Cf::Store,
            Host = Rt::Host,
            Project = Cf::Population,
        >,
    W: WalkEngineServicePort,
    Lg: LanguagePort<Instruments = I, Walk = W>,
    Ld: LoadOutboundPort,
    DiskCo: CorpusOutboundPort,
    MemCo: CorpusOutboundPort,
    Pg: PathGlobsOutboundPort,
    DiscCa: CacheOutboundPort,
    MemCa: CacheOutboundPort,
    FileCa: CacheOutboundPort,
    OffSr: SessionReportOutboundPort,
    LineSr: SessionReportOutboundPort,
    NodeSr: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    RfFn: Fn(&RyoQlQuery, &[HostedRelation]) -> Refusal + Send + Sync,
    SeqSh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    RaySh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    I: Instruments,
    Ad: AdmitServicePort,
    Ac: AnswerCodecServicePort,
    Ki: KeyInputsServicePort,
    Bd: BatchDecodeServicePort<Kit = I>,
    Rt: RouteServicePort,
    Ep: EnginePlanServicePort,
    Cat: CatalogServicePort + Send + Sync,
    ObsHost: SlotObserverServicePort,
{
    type Controller = Self;
    type Globs = Pg::Compiled;
    type Checked<'a, G, E2>
        = CheckedPipelineReader<'a, Self, G>
    where
        Self: 'a,
        G: FnOnce() -> Result<(), E2> + Send + 'a,
        E2: Send + 'a;

    type SlotProject<'a, O>
        = SlotProjectReader<'a, Self, O>
    where
        Self: 'a,
        O: SlotObserverSessionServicePort + 'a;

    type SourceWords = SourceWordsReader<W>;

    fn build_source_words(&self, language: SourceWordsLanguage) -> Self::SourceWords {
        let walk = match language {
            SourceWordsLanguage::Language(lang) => match usize::try_from(u32::from(lang)) {
                Ok(idx) => match self.language().connections().get(idx) {
                    Some(conn) => match conn.as_ref().walk.source_words() {
                        SourceWords::Declared { .. } => Some(Arc::clone(&conn.as_ref().walk)),
                        SourceWords::Undeclared => None,
                    },
                    None => None,
                },
                Err(_) => None,
            },
            SourceWordsLanguage::Fallback => None,
        };
        Self::SourceWords::from(walk)
    }

    fn session_report(&self) -> FormattedSessionReport {
        match &self.bindings.repository.runtime.reporting.session_report {
            SelectedSessionReport::Off(port) => port.report(),
            SelectedSessionReport::CheckSessionLine(port) => port.report(),
            SelectedSessionReport::NodeCountersEvent(port) => port.report(),
        }
    }

    fn cache_persistence(&self) -> CachePersistence {
        self.bindings.repository.storage.cache.persistence()
    }
    fn cache_read(&self) -> Result<Kept, CacheError> {
        self.bindings.repository.storage.cache.read()
    }
    fn cache_keep(&self, updates: &Kept) -> Result<(), CacheError> {
        self.bindings.repository.storage.cache.keep(updates)
    }
    fn cache_build_identity(&self) -> Result<BuildIdentityLookup, CacheError> {
        self.bindings.repository.storage.cache.build_identity()
    }

    fn verify_scheduler(&self) -> Result<(), PipelineError> {
        SchedulerVerification::from(&self.bindings.repository.runtime.scheduler).0
    }
}

impl<
    Cf,
    Sc,
    Lg,
    Ld,
    DiskCo,
    MemCo,
    Pg,
    OffSr,
    LineSr,
    NodeSr,
    Rf,
    RfFn,
    SeqSh,
    RaySh,
    I,
    Ad,
    Ac,
    Ki,
    Bd,
    Rt,
    Ep,
    Cat,
    ObsHost,
    DiscCa,
    MemCa,
    FileCa,
>
    BatchReader<
        I,
        BatchBindings<
            Execution<
                CorePipelineParts<Engines<Sc, Cf>, RuleSelection<Lg, Loading<Ld, Pg>>>,
                PipelineDomain<
                    PipelineAdmission<Ad, ScopeKeys<Arc<Ac>, Ki>>,
                    Planning<PipelineRouting<Rt, Ep>, PipelineAnswers<Cat, Bd>>,
                >,
            >,
            BatchRepository<
                SelectedStorage<
                    Inventory<Arc<SelectedCorpus<DiskCo, MemCo>>, ObsHost>,
                    SelectedCache<DiscCa, MemCa, FileCa>,
                >,
                SelectedRuntime<
                    Reporting<
                        SelectedSessionReport<OffSr, LineSr, NodeSr>,
                        SelectedRefusal<Rf, RfFn>,
                    >,
                    SelectedScheduler<SeqSh, RaySh>,
                >,
            >,
        >,
    >
where
    Cf: CrossFileServicePort<Instruments = I>,
    Sc: ScanServicePort<
            Instruments = I,
            Store = Cf::Store,
            Host = Rt::Host,
            Project = Cf::Population,
        >,
    Lg: LanguagePort<Instruments = I>,
    Ld: LoadOutboundPort,
    DiskCo: CorpusOutboundPort,
    MemCo: CorpusOutboundPort,
    Pg: PathGlobsOutboundPort,
    DiscCa: CacheOutboundPort,
    MemCa: CacheOutboundPort,
    FileCa: CacheOutboundPort,
    OffSr: SessionReportOutboundPort,
    LineSr: SessionReportOutboundPort,
    NodeSr: SessionReportOutboundPort,
    Rf: RefusalOutboundPort,
    RfFn: Fn(&RyoQlQuery, &[HostedRelation]) -> Refusal + Send + Sync,
    SeqSh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    RaySh: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    I: Instruments,
    Ad: AdmitServicePort,
    Ac: AnswerCodecServicePort,
    Ki: KeyInputsServicePort,
    Bd: BatchDecodeServicePort<Kit = I>,
    Rt: RouteServicePort,
    Ep: EnginePlanServicePort,
    Cat: CatalogServicePort + Send + Sync,
    ObsHost: SlotObserverServicePort,
{
    /// Borrow the bound `admit` collaborator.
    fn admit(&self) -> &Ad {
        &self.bindings.execution.domain.admission.admit
    }
    /// Borrow the bound `engine_plan` collaborator.
    fn engine_plan(&self) -> &Ep {
        &self.bindings.execution.domain.planning.routing.engine_plan
    }
    /// Borrow the bound `answer_codec` collaborator.
    fn answer_codec(&self) -> &Ac {
        &self.bindings.execution.domain.admission.keys.answer_codec
    }
    /// Borrow the bound `catalog` collaborator.
    fn catalog(&self) -> &Cat {
        &self.bindings.execution.domain.planning.answers.catalog
    }
    /// Borrow the bound `key_inputs` collaborator.
    fn key_inputs(&self) -> &Ki {
        &self.bindings.execution.domain.admission.keys.key_inputs
    }
    /// Borrow the bound `language` collaborator.
    fn language(&self) -> &Lg {
        &self.bindings.execution.core.rules.language
    }
    /// Borrow the bound `observer_host` collaborator.
    fn observer_host(&self) -> &ObsHost {
        &self.bindings.repository.storage.inventory.observer_host
    }
    /// Borrow the bound `route` collaborator.
    fn route(&self) -> &Rt {
        &self.bindings.execution.domain.planning.routing.route
    }
    /// Borrow the bound `scan` collaborator.
    fn scan(&self) -> &Sc {
        &self.bindings.execution.core.engines.scan
    }
    /// Borrow the bound `cross_file` collaborator.
    fn cross_file(&self) -> &Cf {
        &self.bindings.execution.core.engines.cross_file
    }
    /// Borrow the bound `path_globs` collaborator.
    fn path_globs(&self) -> &Pg {
        &self.bindings.execution.core.rules.loading.path_globs
    }
    /// Lists files from the selected corpus adapter rooted at `root`.
    fn corpus_inventory(
        &self,
        root: &RootPath,
        listing: CorpusListing,
    ) -> Result<CorpusInventory, CorpusError> {
        match self.bindings.repository.storage.inventory.corpus.as_ref() {
            SelectedCorpus::Disk(port, _) => port.inventory(listing),
            SelectedCorpus::DynamicDisk(port) => port
                .for_root(RequestRoot::from(root.clone()))
                .inventory(listing),
            SelectedCorpus::Memory(port) => port.inventory(listing),
        }
    }

    /// Reads one file version via the bound narrow observer host rooted at `root`.
    fn corpus_read(
        &self,
        root: &RootPath,
        entry: CorpusEntry<'_>,
    ) -> Result<FileVersion, CorpusError> {
        self.observer_host()
            .read_entry(root, entry, ReadMeasurement::Unmeasured)
    }

    /// Checks root usability on the selected corpus adapter rooted at `root`.
    fn corpus_root(&self, root: &RootPath) -> RootState {
        match self.bindings.repository.storage.inventory.corpus.as_ref() {
            SelectedCorpus::Disk(port, _) => port.root(),
            SelectedCorpus::DynamicDisk(port) => {
                port.for_root(RequestRoot::from(root.clone())).root()
            }
            SelectedCorpus::Memory(port) => port.root(),
        }
    }

    /// Stats one path on the selected corpus adapter rooted at `root`.
    fn corpus_stat(&self, root: &RootPath, path: &FilePath) -> Result<FileStat, CorpusError> {
        match self.bindings.repository.storage.inventory.corpus.as_ref() {
            SelectedCorpus::Disk(port, _) => port.stat(path),
            SelectedCorpus::DynamicDisk(port) => {
                port.for_root(RequestRoot::from(root.clone())).stat(path)
            }
            SelectedCorpus::Memory(port) => port.stat(path),
        }
    }

    /// Observes one filesystem entry via the bound narrow observer host rooted at `root`.
    fn corpus_observe_entry(&self, root: &RootPath, path: &Path) -> ObservedEntryState {
        self.observer_host().observe_entry(root, path)
    }

    /// Validates one pure parent-ancestor consulted dependency on the selected corpus adapter.
    fn corpus_consulted_ancestor(&self, root: &RootPath, path: &FilePath) -> ConsultedAncestor {
        match self.bindings.repository.storage.inventory.corpus.as_ref() {
            SelectedCorpus::Disk(port, _) => port.consulted_ancestor(path),
            SelectedCorpus::DynamicDisk(port) => port
                .for_root(RequestRoot::from(root.clone()))
                .consulted_ancestor(path),
            SelectedCorpus::Memory(port) => port.consulted_ancestor(path),
        }
    }

    /// Delivers a completed round tally to the selected session reporter.
    fn session_round(&self, tally: &RoundTally) {
        match &self.bindings.repository.runtime.reporting.session_report {
            SelectedSessionReport::Off(port) => port.round(tally),
            SelectedSessionReport::CheckSessionLine(port) => port.round(tally),
            SelectedSessionReport::NodeCountersEvent(port) => port.round(tally),
        }
    }

    /// Explains one refused rule via the selected refusal port or custom closure.
    fn explain_refusal(&self, query: &RyoQlQuery, hosted: &[HostedRelation]) -> Refusal {
        match &self.bindings.repository.runtime.reporting.refusal {
            SelectedRefusal::Port(port) => port.refusal(query, hosted),
            SelectedRefusal::Custom(callback) => callback(query, hosted),
        }
    }

    /// Resolves the deterministic content digest for `catalog` using this session's bounded LRU cache.
    fn session_catalog_digest(&self, catalog: &QueryModuleCatalog) -> ContentDigest {
        let identity = CatalogIdentity::from(catalog);
        {
            let mut guard = self
                .pipeline
                .session()
                .entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mut hit_pos = None;
            for (pos, entry) in guard.catalog_digests.iter().enumerate() {
                if entry.identity == identity {
                    hit_pos = Some(pos);
                    break;
                }
            }
            if let Some(pos) = hit_pos
                && let Some(entry) = guard.catalog_digests.remove(pos)
            {
                let digest = entry.digest;
                guard.catalog_digests.push_back(entry);
                return digest;
            }
        }
        let digest = self.key_inputs().catalog_digest(catalog);
        let mut guard = self
            .pipeline
            .session()
            .entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut already_cached = false;
        for entry in &guard.catalog_digests {
            if entry.identity == identity {
                already_cached = true;
                break;
            }
        }
        if !already_cached {
            if guard.catalog_digests.len() >= SESSION_CACHE {
                let _evicted = guard.catalog_digests.pop_front();
            }
            guard
                .catalog_digests
                .push_back(CachedCatalogDigest { identity, digest });
        }
        digest
    }

    /// Builds ordered [`ScopeRuleSeed`] entries for `specs`, caching each distinct catalog digest.
    fn build_cached_scope_rules(&self, specs: &[AdmittedRuleSpec]) -> Vec<ScopeRuleSeed> {
        let mut seeds = Vec::with_capacity(specs.len());
        for spec in specs {
            let module_digest =
                self.session_catalog_digest(<&QueryModuleCatalog>::from(&spec.query));
            seeds.push(self.key_inputs().build_scope_rule(spec, module_digest));
        }
        seeds
    }

    /// Validates one consulted project dependency against overlays or live corpus state.
    fn validate_consulted_dependency(
        &self,
        dep: &ProjectDependency,
        listed: &ListedSlot,
    ) -> DependencyMatch {
        if let Some(overlay) = listed.overlays.get(&dep.path) {
            let matches = matches!(
                dep.state,
                ProjectDependencyState::Present(expected)
                    if dependency_fingerprint_bytes(EncodedSlice(
                        overlay.source.as_ref().as_bytes()
                    )) == expected
            );
            return if matches {
                DependencyMatch::Matches
            } else {
                DependencyMatch::Stale
            };
        }
        if listed.disk_access != DiskAccess::Permitted {
            let matches = match dep.state {
                ProjectDependencyState::Missing => {
                    let mut found_state = None;
                    for entry in &listed.request.given_project_inventory.entries {
                        if entry.path == dep.path {
                            found_state = Some(entry.state);
                            break;
                        }
                    }
                    match found_state {
                        Some(state) => state == ObservedEntryState::Missing,
                        None => {
                            listed.request.given_project_inventory.completeness
                                == ProjectInventoryCompleteness::CompleteWithinDeclaredScope
                        }
                    }
                }
                ProjectDependencyState::Present(_) => false,
            };
            return if matches {
                DependencyMatch::Matches
            } else {
                DependencyMatch::Stale
            };
        }
        if Path::new(dep.path.as_ref()).components().next() == Some(Component::ParentDir) {
            let matched = match (
                dep.state,
                self.corpus_consulted_ancestor(&listed.root, &dep.path),
            ) {
                (ProjectDependencyState::Missing, ConsultedAncestor::Missing) => true,
                (
                    ProjectDependencyState::Present(expected),
                    ConsultedAncestor::Present(observed),
                ) => observed == expected,
                (
                    ProjectDependencyState::Missing | ProjectDependencyState::Present(_),
                    ConsultedAncestor::Missing
                    | ConsultedAncestor::Present(_)
                    | ConsultedAncestor::Unverifiable,
                ) => false,
            };
            return if matched {
                DependencyMatch::Matches
            } else {
                DependencyMatch::Stale
            };
        }
        let matches = match dep.state {
            ProjectDependencyState::Missing => {
                self.corpus_observe_entry(&listed.root, Path::new(dep.path.as_ref()))
                    == ObservedEntryState::Missing
            }
            ProjectDependencyState::Present(expected) => {
                let Ok(FileStat::Found(stamped)) = self.corpus_stat(&listed.root, &dep.path) else {
                    return DependencyMatch::Stale;
                };
                match self.corpus_read(&listed.root, CorpusEntry::Stamped(&stamped)) {
                    Ok(ver) => {
                        dependency_fingerprint_bytes(EncodedSlice(ver.bytes.as_ref())) == expected
                    }
                    Err(_) => false,
                }
            }
        };
        if matches {
            DependencyMatch::Matches
        } else {
            DependencyMatch::Stale
        }
    }

    /// Encodes one completed report into a [`KeptEntry`] queued for `CacheOutboundPort::keep`.
    fn push_kept_entry(
        &self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        report: &PipelineReport,
        observed_entries: Vec<EntryObservation>,
        consulted_dependencies: Vec<ProjectDependency>,
        entries: &mut Vec<KeptEntry>,
    ) {
        let mut unread_files = Vec::with_capacity(report.unread.len());
        for entry in &report.unread {
            unread_files.push(UnreadRecord {
                path: entry.path.clone(),
                failure: SeedText::from(entry.reason.as_ref()),
            });
        }
        let payload = ScopePayload {
            emitted_rows: report.decoded.rows.clone(),
            skipped_rules: report.decoded.skipped.clone(),
            partial_unknowns: report.decoded.unknowns.clone(),
            unread_files,
            observed_entries,
            consulted_dependencies,
        };
        entries.push(KeptEntry {
            key: slot.scope_key,
            scope: KeptScope {
                whole: KeptRecord::from(self.answer_codec().encode_payload(&payload).0),
            },
        });
    }

    /// Computes a deterministic domain-separated digest of a file's observed [`Stamp`].
    fn digest_stamp(&self, stamp: &Stamp) -> ContentDigest {
        let mut buf = Vec::with_capacity(STAMP_DIGEST_BUFFER_BYTES);
        buf.extend_from_slice(STAMP_DIGEST_DOMAIN);
        match stamp.origin {
            FileOrigin::Disk {
                identity,
                modified,
                changed,
                mode,
            } => {
                buf.push(0_u8);
                buf.extend_from_slice(&u64::from(identity.device).to_le_bytes());
                buf.extend_from_slice(&u64::from(identity.inode).to_le_bytes());
                buf.extend_from_slice(&u64::from(modified).to_le_bytes());
                buf.extend_from_slice(&u64::from(changed).to_le_bytes());
                match mode {
                    #[cfg(any(unix, test))]
                    DiskMode::Posix(bits) => {
                        buf.push(0_u8);
                        buf.extend_from_slice(&u32::from(bits).to_le_bytes());
                    }
                    #[cfg(not(unix))]
                    DiskMode::Unsupported => buf.push(1_u8),
                }
            }
            FileOrigin::Given => buf.push(1_u8),
        }
        buf.extend_from_slice(&u64::from(stamp.size).to_le_bytes());
        let exec_byte = match stamp.executable {
            FileExecutable::PosixNotExecutable => 0_u8,
            FileExecutable::PosixExecutable => 1_u8,
            FileExecutable::Unknown => 2_u8,
            FileExecutable::Unsupported => 3_u8,
        };
        buf.push(exec_byte);
        self.observer_host().digest_bytes(EncodedSlice(&buf))
    }

    /// Classifies every admitted slot file's language in slot order.
    fn classify_slot_languages(
        &self,
        files: &[HeldFile],
        source_language: ResolvedSourceLanguage,
    ) -> Vec<FileLanguage> {
        let lang_plan =
            <Ep as EnginePlanServicePort>::Languages::from((self.engine_plan(), self.language()));
        let mut classified = Vec::with_capacity(files.len());
        for held in files {
            classified.push(
                lang_plan.file_language_for(SourcePath::from(held.path.as_ref()), source_language),
            );
        }
        classified
    }

    /// Computes which languages need per-file notes and which need manifests from `closed_rules`.
    fn compute_closed_project_needs(
        &self,
        closed_rules: &[ClosedRule],
        programs: &Programs,
    ) -> ClosedProjectNeeds {
        if closed_rules.is_empty() {
            return ClosedProjectNeeds::default();
        }
        let description = self.catalog().description();
        let mut wanted_project_rels: BTreeSet<Relation> = BTreeSet::new();
        for closed in closed_rules {
            for base in ProgramBasesView::from((programs, closed.rule))
                .0
                .unwrap_or(&[])
            {
                if let RelationLookup::Found(rel) = self
                    .catalog()
                    .relation_named(NameRef::from(base.name.as_ref()))
                    && self.catalog().scope_of(rel) == RowScope::Project
                {
                    let _inserted = wanted_project_rels.insert(rel);
                }
            }
        }
        if wanted_project_rels.is_empty() {
            return ClosedProjectNeeds::default();
        }
        let connections = self.language().connections();
        let mut needs = ClosedProjectNeeds::default();
        for (idx, conn) in connections.iter().enumerate() {
            let lang_num = LanguageNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
            for &rel in &wanted_project_rels {
                if !matches!(conn.as_ref().project.coverage(rel), Coverage::Absent(_)) {
                    let _ins_manifest = needs.manifest_languages.insert(lang_num);
                    if description.needs_notes(rel) == RelationNotes::Needed {
                        let _ins_notes = needs.notes_languages.insert(lang_num);
                    }
                }
            }
        }
        needs
    }

    /// Checks whether `path` is a manifest recognized by any language in `manifest_languages`.
    fn wanted_manifest_role(
        &self,
        path: &FilePath,
        manifest_languages: &BTreeSet<LanguageNumber>,
    ) -> ManifestRole {
        if manifest_languages.is_empty() {
            return ManifestRole::NotManifest;
        }
        let connections = self.language().connections();
        let spelling = path.as_ref();
        let file_name = Path::new(spelling)
            .file_name()
            .and_then(OsStr::to_str)
            .unwrap_or(spelling);
        let basename = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
        for &lang_num in manifest_languages {
            let idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
            if let Some(conn) = connections.get(idx) {
                for manifest in conn.as_ref().project.manifest_names() {
                    if <&str>::from(*manifest) == basename {
                        return ManifestRole::Manifest;
                    }
                }
            }
        }
        ManifestRole::NotManifest
    }

    /// Computes whether a scanned file needs project notes or manifest capture under `needs`.
    fn project_notes_for_file(
        &self,
        file_lang: FileLanguage,
        path: &FilePath,
        needs: &ClosedProjectNeeds,
    ) -> ProjectNotes {
        let wants_notes = matches!(
            file_lang,
            FileLanguage::Claimed(lang_num) if needs.notes_languages.contains(&lang_num)
        );
        let manifest_role = self.wanted_manifest_role(path, &needs.manifest_languages);
        if wants_notes || manifest_role == ManifestRole::Manifest {
            ProjectNotes::Wanted {
                manifest: manifest_role,
            }
        } else {
            ProjectNotes::Unwanted
        }
    }

    /// Derives the deterministic [`KeptKey`] for one admitted slot, destructuring
    /// [`CorpusQueryRequest`] exhaustively so adding any field forces explicit keying review.
    fn compute_scope_key(
        &self,
        listed: &ListedSlot,
        rule_seeds: Vec<ScopeRuleSeed>,
        prepared_languages: &[PreparedLanguage],
        file_seeds: Vec<FileKeySeed>,
    ) -> KeptKey {
        let CorpusQueryRequest {
            project_inputs,
            given_project_inventory,
            source_language,
            project_search_scope,
            files,
            hosted,
            corpus,
            ..
        } = &listed.request;
        let effective_row_keeping = self.pipeline.effective_row_keeping(&listed.request);
        let effective_unclaimed = self.pipeline.effective_unclaimed(&listed.request);
        let row_keeping_tag = match effective_row_keeping {
            RowKeeping::OnePerKey => DiscriminantTag::from(0_u8),
            RowKeeping::EveryRow => DiscriminantTag::from(1_u8),
        };
        let unclaimed_tag = match effective_unclaimed {
            UnclaimedPolicy::Ignore => DiscriminantTag::from(0_u8),
            UnclaimedPolicy::Report => DiscriminantTag::from(1_u8),
        };

        let project_key = ProjectKeyInputs {
            repository: match &project_inputs.repository {
                RepositorySource::FromCorpus => ProjectRepositoryKey::FromCorpus,
                RepositorySource::Given => ProjectRepositoryKey::Given,
                RepositorySource::Disk(dir) => ProjectRepositoryKey::Disk(EncodedPayload(
                    dir.as_os_str().as_encoded_bytes().to_vec(),
                )),
            },
            inventory: match &project_inputs.inventory {
                ClosedInventory::FromCorpus => ClosedInventoryKey::FromCorpus,
                ClosedInventory::Listed(paths) => ClosedInventoryKey::Listed(paths.as_ref()),
            },
            given_project_inventory,
            project_search_scope,
            corpus_mode: match corpus {
                Corpus::Given(_) => CorpusModeKey::Given,
                Corpus::Disk(CorpusListing::Walked) => CorpusModeKey::DiskWalked,
                Corpus::Disk(CorpusListing::Listed(_)) => CorpusModeKey::DiskListed,
            },
        };
        let mut glob_seeds = Vec::with_capacity(files.len());
        for glob in files {
            glob_seeds.push(SeedText::from(glob.as_ref()));
        }
        let mut hosted_digests = Vec::with_capacity(hosted.len());
        for rel in hosted {
            hosted_digests.push(self.key_inputs().host_relation_digest(rel));
        }
        let scope_seed = ScopeKeySeed {
            languages: language_seeds_from(prepared_languages),
            source_language: match source_language {
                SourceLanguage::Recognized => SeedText::from(RECOGNIZED_LANGUAGE_SEED),
                SourceLanguage::Named(name) => SeedText::from(name.as_ref()),
            },
            root: SeedText::from(listed.root.as_ref()),
            rules: rule_seeds,
            globs: glob_seeds,
            hosted: hosted_digests,
            project_digest: self.key_inputs().digest_project_inputs(&project_key),
            row_keeping: row_keeping_tag,
            unclaimed: unclaimed_tag,
            files: file_seeds,
        };
        KeptKey::from(self.answer_codec().derive_scope_key(&scope_seed).0)
    }

    /// Validates that any explicit disk repository or request root matches the configured disk
    /// corpus authority.
    fn validate_disk_roots(
        &self,
        root: &RootPath,
        request: &CorpusQueryRequest,
    ) -> Result<(), PipelineError> {
        match self.bindings.repository.storage.inventory.corpus.as_ref() {
            SelectedCorpus::Disk(_, configured_root) => {
                if let RepositorySource::Disk(repo_root) = &request.project_inputs.repository
                    && repo_root.as_path() != Path::new(configured_root.as_ref())
                {
                    return Err(PipelineError::Io {
                        what: Port::Corpus,
                        reason: ReadFailure::from(format!(
                            "project repository root `{}` does not match configured disk corpus root `{}`",
                            repo_root.display(),
                            configured_root.as_ref()
                        )),
                    });
                }
                if matches!(request.corpus, Corpus::Disk(_))
                    && Path::new(root.as_ref()) != Path::new(configured_root.as_ref())
                {
                    return Err(PipelineError::Io {
                        what: Port::Corpus,
                        reason: ReadFailure::from(format!(
                            "request root `{}` does not match configured disk corpus root `{}`",
                            root.as_ref(),
                            configured_root.as_ref()
                        )),
                    });
                }
            }
            SelectedCorpus::DynamicDisk(_) => {
                if let RepositorySource::Disk(repo_root) = &request.project_inputs.repository
                    && repo_root.as_path() != Path::new(root.as_ref())
                {
                    return Err(PipelineError::Io {
                        what: Port::Corpus,
                        reason: ReadFailure::from(format!(
                            "project repository root `{}` does not match request root `{}`",
                            repo_root.display(),
                            root.as_ref()
                        )),
                    });
                }
            }
            SelectedCorpus::Memory(_) => {}
        }
        Ok(())
    }

    /// Walks or merges each request's inventory on the calling thread, canonicalizing effective
    /// paths into [`SortedPaths`] before admission, `FileId` assignment, and glob selection.
    fn collect_listed_slots(
        &self,
        requests: Vec<CorpusQueryRequest>,
        results: &mut [Option<Result<PipelineReport, PipelineError>>],
    ) -> Vec<ListedSlot> {
        let mut listed_slots = Vec::with_capacity(requests.len());
        for (slot, request) in requests.into_iter().enumerate() {
            let Some(root_str) = request.root.to_str() else {
                if let Some(cell) = results.get_mut(slot) {
                    *cell = Some(Err(PipelineError::PathNotText { path: request.root }));
                }
                continue;
            };
            let root = RootPath::from(root_str.to_owned());
            if let Err(err) = self.validate_disk_roots(&root, &request) {
                if let Some(cell) = results.get_mut(slot) {
                    *cell = Some(Err(err));
                }
                continue;
            }
            let beside_entries: Vec<OverlayEntry> =
                request.beside.iter().map(case_to_overlay).collect();
            match &request.corpus {
                Corpus::Given(sources) => {
                    let given_entries: Vec<OverlayEntry> =
                        sources.iter().map(case_to_overlay).collect();
                    let merged = self
                        .route()
                        .merge_overlays(&[], &given_entries, &beside_entries);
                    listed_slots.push(ListedSlot {
                        slot: ScopeIndex::from(slot),
                        request,
                        root,
                        paths: SortedPaths::from(merged.paths),
                        overlays: merged.effective,
                        disk_access: DiskAccess::GivenOnly,
                        walk_unread: Vec::new(),
                        walk_entries: BTreeMap::new(),
                    });
                }
                Corpus::Disk(listing) => match self.corpus_inventory(&root, listing.clone()) {
                    Ok(inventory) => {
                        let extracted = extract_inventory(inventory);
                        let merged =
                            self.route()
                                .merge_overlays(&extracted.paths, &[], &beside_entries);
                        listed_slots.push(ListedSlot {
                            slot: ScopeIndex::from(slot),
                            request,
                            root,
                            paths: SortedPaths::from(merged.paths),
                            overlays: merged.effective,
                            disk_access: DiskAccess::Permitted,
                            walk_unread: extracted.unread,
                            walk_entries: extracted.entries,
                        });
                    }
                    Err(err) => {
                        if let Some(cell) = results.get_mut(slot) {
                            *cell = Some(Err(PipelineError::Io {
                                what: Port::Corpus,
                                reason: ReadFailure::from(err.to_string()),
                            }));
                        }
                    }
                },
            }
        }
        listed_slots
    }

    /// Reads the cache once, serves valid hits, and degrades cache read errors to misses.
    fn lookup_kept_slots(
        &self,
        admitted: Vec<AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>>,
        answers: &mut Vec<SlotAnswer>,
        counters: &mut BatchCounters,
    ) -> Vec<AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>> {
        let kept_point = PointName::from(QueryPoint::Kept);
        let kept_start = self.pipeline.instruments().enter(kept_point);
        let snapshot = match self.cache_read() {
            Ok(kept) => kept,
            Err(cache_err) => {
                self.pipeline
                    .instruments()
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Refused));
                let key = SessionFailureReason::from(cache_err.to_string());
                let count = counters.cache_reasons.entry(key).or_default();
                *count = Count::from(usize::from(*count).saturating_add(1_usize));
                self.pipeline.instruments().leave(kept_start, &[]);
                return admitted;
            }
        };
        let mut pending = Vec::new();
        let mut cache_hits = 0_usize;
        for item in admitted {
            let Some(entry) = find_kept_scope_entry(&snapshot.scopes, item.scope_key) else {
                self.pipeline
                    .instruments()
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Missing));
                pending.push(item);
                continue;
            };
            let Ok(payload) = self
                .answer_codec()
                .decode_payload(EncodedSlice(entry.scope.whole.as_ref()))
            else {
                self.pipeline
                    .instruments()
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Corrupt));
                pending.push(item);
                continue;
            };
            let mut obs_valid = payload.observed_entries.is_empty();
            if !obs_valid && item.listed.disk_access == DiskAccess::Permitted {
                obs_valid = true;
                for obs in &payload.observed_entries {
                    if self.corpus_observe_entry(&item.listed.root, Path::new(obs.path.as_ref()))
                        != obs.state
                    {
                        obs_valid = false;
                        break;
                    }
                }
            }
            let mut deps_valid = true;
            if obs_valid {
                for dep in &payload.consulted_dependencies {
                    if self.validate_consulted_dependency(dep, &item.listed)
                        != DependencyMatch::Matches
                    {
                        deps_valid = false;
                        break;
                    }
                }
            }
            if !obs_valid || !deps_valid {
                self.pipeline
                    .instruments()
                    .outcome(kept_point, OutcomeName::from(QueryOutcome::Missing));
                pending.push(item);
                continue;
            }
            cache_hits = cache_hits.saturating_add(1_usize);
            self.pipeline
                .instruments()
                .outcome(kept_point, OutcomeName::from(QueryOutcome::Found));
            let mut unread = Vec::with_capacity(payload.unread_files.len());
            for record in payload.unread_files {
                unread.push(Unread {
                    path: record.path,
                    reason: ReadFailure::from(String::from(record.failure)),
                });
            }
            let mut report = PipelineReport {
                decoded: DecodedAnswer {
                    rows: payload.emitted_rows,
                    skipped: payload.skipped_rules,
                    unknowns: payload.partial_unknowns,
                },
                unread,
            };
            merge_walk_unread(&mut report, &item.listed.walk_unread);
            answers.push(SlotAnswer {
                slot: item.listed.slot,
                answer: Ok(report),
            });
        }
        self.pipeline.instruments().leave(
            kept_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsOut),
                value: CountAmount::from(u64::try_from(cache_hits).unwrap_or(u64::MAX)),
            }],
        );
        pending
    }

    /// Admits one listed slot, compiles globs, stat-admits effective file versions, and computes its key.
    fn admit_slot(
        &self,
        listed: ListedSlot,
        prepared_languages: &[PreparedLanguage],
    ) -> Result<AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>, PipelineError> {
        let admit_point = PointName::from(QueryPoint::Admit);
        let admit_start = self.pipeline.instruments().enter(admit_point);
        let mut linked_names = Vec::with_capacity(prepared_languages.len());
        for lang in prepared_languages {
            linked_names.push(lang.name.clone());
        }
        let source_language = match self
            .admit()
            .resolve_source_language(&listed.request.source_language, &linked_names)
        {
            Ok(lang) => lang,
            Err(err) => {
                self.pipeline
                    .instruments()
                    .outcome(admit_point, OutcomeName::from(QueryOutcome::Refused));
                self.pipeline.instruments().leave(admit_start, &[]);
                return Err(admit_to_pipeline_error(err));
            }
        };
        let hosted = match self.admit().validate_host_relations(&listed.request.hosted) {
            Ok(rels) => rels.0,
            Err(err) => {
                self.pipeline
                    .instruments()
                    .outcome(admit_point, OutcomeName::from(QueryOutcome::Refused));
                self.pipeline.instruments().leave(admit_start, &[]);
                return Err(admit_to_pipeline_error(err));
            }
        };
        let specs = build_admitted_specs(&listed.request);
        let ordinals = self.admit().assign_rule_ordinals(&specs);
        let observations = match self.admit().resolve_observations(&specs, &ordinals) {
            Ok(obs) => obs,
            Err(err) => {
                self.pipeline
                    .instruments()
                    .outcome(admit_point, OutcomeName::from(QueryOutcome::Refused));
                self.pipeline.instruments().leave(admit_start, &[]);
                return Err(admit_to_pipeline_error(err));
            }
        };
        let compiled_globs = match self.compile_slot_globs(&listed.request) {
            Ok(globs) => globs,
            Err(err) => {
                self.pipeline
                    .instruments()
                    .outcome(admit_point, OutcomeName::from(QueryOutcome::Refused));
                self.pipeline.instruments().leave(admit_start, &[]);
                return Err(err);
            }
        };
        let canonical_paths = listed.paths.as_ref();
        let persistence = self.cache_persistence();
        let mut files = Vec::with_capacity(canonical_paths.len());
        let mut file_seeds = if persistence == CachePersistence::Active {
            Vec::with_capacity(canonical_paths.len())
        } else {
            Vec::new()
        };
        for path in canonical_paths {
            let held = self.read_effective_file(path, &listed);
            if persistence == CachePersistence::Active {
                file_seeds.push(FileKeySeed {
                    path: held.path.clone(),
                    mode: held.mode_bits,
                    executable: held.executable_tag,
                    read_state: read_state_tag(held.failure.as_ref()),
                    content: held.content,
                });
            }
            files.push(held);
        }
        let rule_seeds = self.build_cached_scope_rules(&specs);
        let scope_key = if persistence == CachePersistence::Active {
            self.compute_scope_key(&listed, rule_seeds.clone(), prepared_languages, file_seeds)
        } else {
            KeptKey::default()
        };
        self.pipeline.instruments().leave(
            admit_start,
            &[MeasurementCount {
                name: CountName::from(QueryCount::RowsIn),
                value: CountAmount::from(u64::try_from(specs.len()).unwrap_or(u64::MAX)),
            }],
        );
        Ok(AdmittedSlot {
            listed,
            source_language,
            hosted,
            specs,
            rule_seeds,
            observations,
            request_globs: compiled_globs.request,
            rule_globs: compiled_globs.rules,
            files,
            scope_key,
        })
    }

    /// Parses and compiles one glob slice via `PathGlobsOutboundPort`.
    fn compile_one_glob_list(
        &self,
        globs: &[Glob],
    ) -> Result<<Pg as PathGlobsOutboundPort>::Compiled, PipelineError> {
        for glob in globs {
            if let Err(err) = self.path_globs().parse(glob) {
                return Err(PipelineError::Execution {
                    reason: Message::from(err.to_string()),
                });
            }
        }
        match self.path_globs().compile(globs) {
            Ok(compiled) => Ok(compiled),
            Err(err) => Err(PipelineError::Execution {
                reason: Message::from(err.to_string()),
            }),
        }
    }

    /// Compiles request-level and per-rule include/exclude globs via `PathGlobsOutboundPort`.
    fn compile_slot_globs(
        &self,
        request: &CorpusQueryRequest,
    ) -> Result<CompiledSlotGlobs<<Pg as PathGlobsOutboundPort>::Compiled>, PipelineError> {
        let globs_start = self
            .pipeline
            .instruments()
            .enter(PointName::from(QueryPoint::Globs));
        let request_globs = match self.compile_one_glob_list(&request.files) {
            Ok(compiled) => compiled,
            Err(err) => {
                self.pipeline.instruments().leave(globs_start, &[]);
                return Err(err);
            }
        };
        let mut rules = Vec::with_capacity(request.rules.len());
        for named in request.rules.values() {
            let include = match self.compile_one_glob_list(&named.include) {
                Ok(compiled) => compiled,
                Err(err) => {
                    self.pipeline.instruments().leave(globs_start, &[]);
                    return Err(err);
                }
            };
            let exclude = match self.compile_one_glob_list(&named.exclude) {
                Ok(compiled) => compiled,
                Err(err) => {
                    self.pipeline.instruments().leave(globs_start, &[]);
                    return Err(err);
                }
            };
            rules.push(RuleGlobs { include, exclude });
        }
        self.pipeline.instruments().leave(globs_start, &[]);
        Ok(CompiledSlotGlobs {
            request: request_globs,
            rules,
        })
    }

    /// Admits one statted or walked [`StampedEntry`]: rejects files exceeding
    /// [`MAX_READ_FILE_BYTES`] upfront, hashes in-memory `FileOrigin::Given` bytes directly so
    /// same-size in-memory edits never collide in cache, and stat-admits `FileOrigin::Disk` files
    /// without serial disk reads.
    fn admit_stamped(&self, root: &RootPath, path: &FilePath, stamped: StampedEntry) -> HeldFile {
        let stamp = stamped.stamp;
        if u64::from(stamp.size) > MAX_READ_FILE_BYTES {
            return HeldFile {
                path: path.clone(),
                source: HeldSource::Unavailable,
                failure: Some(corpus_error_to_held_failure(CorpusError::TooLarge {
                    path: path.clone(),
                    size: stamp.size,
                })),
                executable: to_engine_executable(stamp.executable),
                mode_bits: mode_bits_from_stamp(&stamp),
                executable_tag: executable_tag(stamp.executable),
                content: self.answer_codec().digest_bytes(EncodedSlice(&[])),
            };
        }
        if matches!(stamp.origin, FileOrigin::Given) {
            return match self.corpus_read(root, CorpusEntry::Stamped(&stamped)) {
                Ok(version) => {
                    let bytes = version.bytes.as_ref().to_vec();
                    let content = self.answer_codec().digest_bytes(EncodedSlice(&bytes));
                    HeldFile {
                        path: path.clone(),
                        source: HeldSource::Resident(HeldBytes(bytes)),
                        failure: None,
                        executable: to_engine_executable(version.stamp.executable),
                        mode_bits: mode_bits_from_stamp(&version.stamp),
                        executable_tag: executable_tag(version.stamp.executable),
                        content,
                    }
                }
                Err(err) => HeldFile {
                    path: path.clone(),
                    source: HeldSource::Unavailable,
                    failure: Some(corpus_error_to_held_failure(err)),
                    executable: EngineExecutable::NotExecutable,
                    mode_bits: FileModeBits(0_u32),
                    executable_tag: ExecutableFlagTag(2_u8),
                    content: self.answer_codec().digest_bytes(EncodedSlice(&[])),
                },
            };
        }
        HeldFile {
            path: path.clone(),
            source: HeldSource::OnDisk {
                entry: OwnedCorpusEntry::Stamped(stamped),
                length: ByteLength::from(u64::from(stamp.size)),
            },
            failure: None,
            executable: to_engine_executable(stamp.executable),
            mode_bits: mode_bits_from_stamp(&stamp),
            executable_tag: executable_tag(stamp.executable),
            content: self.digest_stamp(&stamp),
        }
    }

    /// Admits one effective file version from overlay or `CorpusOutboundPort` via stat-only metadata,
    /// keeping only overlays and in-memory `Given` entries resident and deferring all disk reads
    /// to parallel workers.
    fn read_effective_file(&self, path: &FilePath, listed: &ListedSlot) -> HeldFile {
        if let Some(overlay) = listed.overlays.get(path) {
            let bytes = overlay.source.as_ref().as_bytes().to_vec();
            let content = self.answer_codec().digest_bytes(EncodedSlice(&bytes));
            let exec_tag = match overlay.permission {
                EngineExecutable::Executable => ExecutableFlagTag(1_u8),
                EngineExecutable::NotExecutable => ExecutableFlagTag(0_u8),
            };
            return HeldFile {
                path: path.clone(),
                source: HeldSource::Resident(HeldBytes(bytes)),
                failure: None,
                executable: overlay.permission,
                mode_bits: FileModeBits(0_u32),
                executable_tag: exec_tag,
                content,
            };
        }
        if listed.disk_access == DiskAccess::GivenOnly {
            return HeldFile {
                path: path.clone(),
                source: HeldSource::Unavailable,
                failure: Some(HeldReadFailure {
                    kind: ReadFailureKind::Missing,
                    reason: InputReadFailure::from(MISSING_SOURCE_MESSAGE.to_owned()),
                }),
                executable: EngineExecutable::NotExecutable,
                mode_bits: FileModeBits(0_u32),
                executable_tag: ExecutableFlagTag(2_u8),
                content: self.answer_codec().digest_bytes(EncodedSlice(&[])),
            };
        }
        if let Some(OwnedCorpusEntry::Stamped(stamped)) = listed.walk_entries.get(path) {
            return self.admit_stamped(&listed.root, path, stamped.clone());
        }
        match self.corpus_stat(&listed.root, path) {
            Ok(FileStat::Found(stamped)) => self.admit_stamped(&listed.root, path, stamped),
            Ok(FileStat::Missing) => HeldFile {
                path: path.clone(),
                source: HeldSource::Unavailable,
                failure: Some(HeldReadFailure {
                    kind: ReadFailureKind::Missing,
                    reason: InputReadFailure::from(MISSING_SOURCE_MESSAGE.to_owned()),
                }),
                executable: EngineExecutable::NotExecutable,
                mode_bits: FileModeBits(0_u32),
                executable_tag: ExecutableFlagTag(2_u8),
                content: self.answer_codec().digest_bytes(EncodedSlice(&[])),
            },
            Ok(FileStat::NotAFile(_)) => HeldFile {
                path: path.clone(),
                source: HeldSource::Unavailable,
                failure: Some(HeldReadFailure {
                    kind: ReadFailureKind::Unreadable,
                    reason: InputReadFailure::from(NOT_A_FILE_MESSAGE.to_owned()),
                }),
                executable: EngineExecutable::NotExecutable,
                mode_bits: FileModeBits(0_u32),
                executable_tag: ExecutableFlagTag(2_u8),
                content: self.answer_codec().digest_bytes(EncodedSlice(&[])),
            },
            Err(err) => HeldFile {
                path: path.clone(),
                source: HeldSource::Unavailable,
                failure: Some(corpus_error_to_held_failure(err)),
                executable: EngineExecutable::NotExecutable,
                mode_bits: FileModeBits(0_u32),
                executable_tag: ExecutableFlagTag(2_u8),
                content: self.answer_codec().digest_bytes(EncodedSlice(&[])),
            },
        }
    }

    /// Loads missing rule groups once, executes slots, and queues cache entries BEFORE merging
    /// walk-time unread records.
    fn execute_pending_slots(
        &self,
        pending: &[AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>],
        prepared_languages: &[PreparedLanguage],
        counters: &mut BatchCounters,
        entries: &mut Vec<KeptEntry>,
    ) -> Vec<SlotAnswer> {
        let mut loaded_groups = self.load_pending_groups(pending, prepared_languages);
        let mut results = Vec::with_capacity(pending.len());
        for (pending_idx, slot) in pending.iter().enumerate() {
            if let Some(refusal) = loaded_groups.refusals.remove(&SlotIndex::from(pending_idx)) {
                results.push(SlotAnswer {
                    slot: slot.listed.slot,
                    answer: Err(refusal),
                });
                continue;
            }
            if slot.specs.is_empty() {
                let mut report = PipelineReport::default();
                let mut has_unstable = false;
                for held in &slot.files {
                    if let Some(failure) = held.failure.as_ref()
                        && failure.kind == ReadFailureKind::Unstable
                    {
                        has_unstable = true;
                        break;
                    }
                }
                if !has_unstable && self.cache_persistence() == CachePersistence::Active {
                    self.push_kept_entry(slot, &report, Vec::new(), Vec::new(), entries);
                }
                merge_walk_unread(&mut report, &slot.listed.walk_unread);
                results.push(SlotAnswer {
                    slot: slot.listed.slot,
                    answer: Ok(report),
                });
                continue;
            }
            let Some(loaded_state) = loaded_groups
                .loaded
                .get(pending_idx)
                .and_then(Option::as_ref)
            else {
                results.push(SlotAnswer {
                    slot: slot.listed.slot,
                    answer: Err(PipelineError::Execution {
                        reason: Message::from(MISSING_PROGRAMS_MESSAGE),
                    }),
                });
                continue;
            };
            match self.execute_single_slot(slot, loaded_state, prepared_languages, counters) {
                Ok(mut executed) => {
                    if executed.eligibility == PublishEligibility::Publishable
                        && self.cache_persistence() == CachePersistence::Active
                    {
                        self.push_kept_entry(
                            slot,
                            &executed.report,
                            executed.observed_entries,
                            executed.consulted_dependencies,
                            entries,
                        );
                    }
                    merge_walk_unread(&mut executed.report, &slot.listed.walk_unread);
                    results.push(SlotAnswer {
                        slot: slot.listed.slot,
                        answer: Ok(executed.report),
                    });
                }
                Err(err) => results.push(SlotAnswer {
                    slot: slot.listed.slot,
                    answer: Err(err),
                }),
            }
        }
        results
    }

    /// Resolves cached admissions and invokes `LoadOutboundPort::load` once for all missing slots.
    fn load_pending_groups(
        &self,
        pending: &[AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>],
        prepared_languages: &[PreparedLanguage],
    ) -> LoadedPendingGroups {
        let mut slot_hosted = Vec::with_capacity(pending.len());
        for (idx, slot) in pending.iter().enumerate() {
            slot_hosted.push(SlotHosted {
                slot: SlotIndex::from(idx),
                hosted: slot.hosted.clone(),
            });
        }
        let groups = self.admit().partition_compatible_groups(&slot_hosted);
        let mut linked_languages = Vec::with_capacity(prepared_languages.len());
        for lang in prepared_languages {
            linked_languages.push(lang.linked.clone());
        }
        let lang_seeds = language_seeds_from(prepared_languages);
        let mut loaded_per_pending: Vec<Option<LoadedGroupState>> =
            Vec::with_capacity(pending.len());
        loaded_per_pending.resize_with(pending.len(), Option::default);
        let mut missing_indices = Vec::new();
        for (pending_idx, slot) in pending.iter().enumerate() {
            if slot.specs.is_empty() {
                continue;
            }
            let key = self.key_inputs().group_admission_key_from_rules(
                &slot.rule_seeds,
                &slot.hosted,
                &lang_seeds,
            );
            if let Some(cached) = self.pipeline.session_cache_get(key) {
                if let Some(cell) = loaded_per_pending.get_mut(pending_idx) {
                    *cell = Some(LoadedGroupState {
                        programs: cached.programs,
                        requirements: cached.requirements,
                    });
                }
            } else {
                missing_indices.push(PendingAdmission {
                    pending_index: SlotIndex::from(pending_idx),
                    cache_key: key,
                });
            }
        }
        let ordered_missing = order_missing_by_groups(&groups, &missing_indices);
        let mut load_refusals = BTreeMap::new();
        if !ordered_missing.is_empty() {
            let load_point = PointName::from(QueryPoint::Load);
            let load_start = self.pipeline.instruments().enter(load_point);
            let loaded_batch =
                self.load_missing_slots(pending, &ordered_missing, &linked_languages);
            let loaded_count = loaded_batch.len();
            for (admission, loaded) in ordered_missing.iter().zip(loaded_batch) {
                let pending_idx = usize::from(admission.pending_index);
                if let Some(slot) = pending.get(pending_idx) {
                    if let Some(first_refusal) = loaded.refused.first() {
                        self.pipeline
                            .instruments()
                            .outcome(load_point, OutcomeName::from(QueryOutcome::Refused));
                        let err = self.map_rule_refusal(slot, first_refusal);
                        let _prev = load_refusals.insert(admission.pending_index, err);
                    } else {
                        let requirements =
                            Arc::new(ScreenRequirements::for_programs(&loaded.programs));
                        self.pipeline.session_cache_put(
                            admission.cache_key,
                            loaded.programs.clone(),
                            Arc::clone(&requirements),
                        );
                        if let Some(cell) = loaded_per_pending.get_mut(pending_idx) {
                            *cell = Some(LoadedGroupState {
                                programs: loaded.programs,
                                requirements,
                            });
                        }
                    }
                }
            }
            self.pipeline.instruments().leave(
                load_start,
                &[MeasurementCount {
                    name: CountName::from(QueryCount::RowsOut),
                    value: CountAmount::from(u64::try_from(loaded_count).unwrap_or(u64::MAX)),
                }],
            );
        }
        LoadedPendingGroups {
            loaded: loaded_per_pending,
            refusals: load_refusals,
        }
    }

    /// Invokes `LoadOutboundPort::load` once with all missing slots in first-occurrence order.
    fn load_missing_slots(
        &self,
        pending: &[AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>],
        ordered_missing: &[PendingAdmission],
        linked_languages: &[LinkedLanguage],
    ) -> Vec<LoadedRules> {
        let mut owned_groups = Vec::with_capacity(ordered_missing.len());
        for admission in ordered_missing {
            if let Some(slot) = pending.get(usize::from(admission.pending_index)) {
                owned_groups.push(OwnedRuleGroup {
                    packs: self
                        .engine_plan()
                        .build_rule_packs(&slot.specs, &slot.observations)
                        .0,
                    hosted: slot.hosted.as_slice(),
                });
            }
        }
        let per_group_pack_rules = collect_load_rules(&owned_groups);
        let per_group_packs = collect_load_packs(&owned_groups, &per_group_pack_rules);
        let groups = collect_load_groups(&owned_groups, &per_group_packs, linked_languages);
        self.bindings
            .execution
            .core
            .rules
            .loading
            .load
            .load(LoadGroups {
                groups: groups.as_slice(),
            })
            .0
    }

    /// Maps a load-time [`RefusedRule`] to its [`PipelineError`].
    fn map_rule_refusal(
        &self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        refused: &RefusedRule,
    ) -> PipelineError {
        let idx = usize::try_from(u32::from(refused.rule)).unwrap_or(usize::MAX);
        let Some(spec) = slot.specs.get(idx) else {
            return PipelineError::Execution {
                reason: Message::from(refused.refusal.to_string()),
            };
        };
        match self.admit().classify_rule_refusal(&refused.refusal) {
            RefusalDisposition::MissingParameter => PipelineError::MissingParameter {
                id: spec.id.clone(),
            },
            RefusalDisposition::UnknownKind { reason } => PipelineError::Unrunnable {
                id: spec.id.clone(),
                reason: Message::from(String::from(reason)),
            },
            RefusalDisposition::ConsultRefusalPort { fallback } => {
                match self.explain_refusal(&spec.query, &slot.hosted) {
                    Refusal::Spanned(error) => PipelineError::Rule {
                        id: spec.id.clone(),
                        error,
                    },
                    Refusal::Unspanned => PipelineError::Unrunnable {
                        id: spec.id.clone(),
                        reason: Message::from(String::from(fallback)),
                    },
                }
            }
        }
    }

    /// Routes admitted files into balanced worker shards and records `QueryPoint::Route`.
    fn route_slot_shards(
        &self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        selected_per_rule: &[SelectedRuleFiles],
        programs: &Programs,
        scan_bindings: &[ScanBinding],
        rule_requests: &[RequestPlace],
    ) -> RoutedShards {
        let route_start = self
            .pipeline
            .instruments()
            .enter(PointName::from(QueryPoint::Route));
        let lengths = collect_route_file_lengths(&slot.files);
        let routed = self.engine_plan().build_routed_shards_with_keeping(
            &lengths,
            &slot.specs,
            selected_per_rule,
            programs,
            scan_bindings,
            &RoutingPolicy {
                shard_budget: ShardBudget::from(MAX_SCAN_SHARDS),
                rows: self.pipeline.effective_row_keeping(&slot.listed.request),
                rule_requests,
            },
        );
        self.pipeline.instruments().leave(
            route_start,
            &[
                MeasurementCount {
                    name: CountName::from(QueryCount::RowsIn),
                    value: CountAmount::from(u64::try_from(slot.files.len()).unwrap_or(u64::MAX)),
                },
                MeasurementCount {
                    name: CountName::from(QueryCount::RowsOut),
                    value: CountAmount::from(
                        u64::try_from(routed.shards.len()).unwrap_or(u64::MAX),
                    ),
                },
            ],
        );
        routed
    }

    /// Executes steps 4 through 7 for one admitted slot with resident `Programs`.
    fn execute_single_slot(
        &self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        loaded: &LoadedGroupState,
        prepared_languages: &[PreparedLanguage],
        counters: &mut BatchCounters,
    ) -> Result<ExecutedSlotReport, PipelineError> {
        let overlay_path_set: BTreeSet<FilePath> = slot.listed.overlays.keys().cloned().collect();
        let observer = <ObsHost as SlotObserverServicePort>::Observer::from((
            self.observer_host(),
            SlotProjectInit {
                root: &slot.listed.root,
                overlay_paths: &overlay_path_set,
                given_inventory: &slot.listed.request.given_project_inventory,
                search_scope: &slot.listed.request.project_search_scope,
                disk_access: slot.listed.disk_access,
                slot_files: &slot.files,
            },
        ));
        let mut slot_project = <Self as BatchServicePort>::SlotProject::from((self, observer));
        slot_project.execute_slot(slot, loaded, prepared_languages, counters)
    }

    /// Reports whether any linked language walk declares a named relation matching `name`.
    fn any_connection_declares(&self, name: NameRef<'_>) -> UnclaimedPolicy {
        let target = <&str>::from(name);
        for connection in self.language().connections() {
            for decl in connection.as_ref().walk.named_declarations() {
                if <&str>::from(decl.name) == target {
                    return UnclaimedPolicy::Report;
                }
            }
        }
        UnclaimedPolicy::Ignore
    }

    /// Reports whether any active rule in `slot` reads a language or project relation requiring
    /// unclaimed-file diagnostics under [`UnclaimedPolicy::Report`].
    fn slot_needs_language(
        &self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        loaded_programs: &Programs,
    ) -> UnclaimedPolicy {
        if self.pipeline.effective_unclaimed(&slot.listed.request) != UnclaimedPolicy::Report {
            return UnclaimedPolicy::Ignore;
        }
        let description = self.catalog().description();
        for rule_idx in 0_usize..slot.specs.len() {
            let ordinal = RuleOrdinal::from(u32::try_from(rule_idx).unwrap_or(u32::MAX));
            for base in ProgramBasesView::from((loaded_programs, ordinal))
                .0
                .unwrap_or(&[])
            {
                let base_name = NameRef::from(base.name.as_ref());
                match self.catalog().relation_named(base_name) {
                    RelationLookup::Found(relation) => {
                        if matches!(
                            description.provenance_of(relation),
                            Provenance::Trees | Provenance::Manifests
                        ) {
                            return UnclaimedPolicy::Report;
                        }
                    }
                    RelationLookup::NotARelation => {
                        if self.any_connection_declares(base_name) == UnclaimedPolicy::Report {
                            return UnclaimedPolicy::Report;
                        }
                    }
                }
            }
        }
        UnclaimedPolicy::Ignore
    }

    /// Collects sorted, deduplicated [`Unread`] records for `slot`, reporting unclaimed non-code
    /// files only under [`UnclaimedPolicy::Report`] when at least one rule reads a language or
    /// project relation.
    fn collect_slot_unread(
        &self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
        loaded_programs: &Programs,
        file_languages: &[FileLanguage],
        worker_failures: &BTreeMap<FileIndex, HeldReadFailure>,
    ) -> Vec<Unread> {
        let connections = self.language().connections();
        let needs_language =
            self.slot_needs_language(slot, loaded_programs) == UnclaimedPolicy::Report;
        let mut unread = Vec::new();
        for ((file_idx, held), file_lang) in
            slot.files.iter().enumerate().zip(file_languages.iter())
        {
            let effective_failure = match held.failure.as_ref() {
                Some(failure) => Some(failure),
                None => worker_failures.get(&FileIndex::from(file_idx)),
            };
            if let Some(failure) = effective_failure {
                unread.push(Unread {
                    path: held.path.clone(),
                    reason: ReadFailure::from(failure.reason.clone()),
                });
            } else if needs_language
                && slot.listed.request.source_language == SourceLanguage::Recognized
                && *file_lang == FileLanguage::Unclaimed
                && self.language().reads_manifest(&held.path) != ManifestReading::Read
            {
                let mut is_config = false;
                for connection in connections {
                    if connection
                        .as_ref()
                        .project
                        .primary_role(SourcePath::from(held.path.as_ref()))
                        == PrimaryFileRole::Configuration
                    {
                        is_config = true;
                        break;
                    }
                }
                if !is_config {
                    unread.push(Unread {
                        path: held.path.clone(),
                        reason: ReadFailure::from(UNCLAIMED_LANGUAGE_REASON.to_owned()),
                    });
                }
            } else {
                // Claimed or ignored file produces no unread entry.
            }
        }
        sort_and_dedup_unread(&mut unread);
        unread
    }

    /// Evaluates compiled request and rule globs against the slot's canonical [`SortedPaths`].
    fn select_rule_files(
        &self,
        slot: &AdmittedSlot<<Pg as PathGlobsOutboundPort>::Compiled>,
    ) -> Vec<SelectedRuleFiles> {
        let mut selected_per_rule = Vec::with_capacity(slot.specs.len());
        let mut tmp_selected = SelectedGlobPaths::default();
        for rule_glob in &slot.rule_globs {
            let includes = [&slot.request_globs, &rule_glob.include];
            self.path_globs().select(
                &slot.listed.paths,
                &includes,
                &rule_glob.exclude,
                &mut tmp_selected,
            );
            let mut files = BTreeSet::new();
            for num in &tmp_selected {
                if let Ok(idx) = usize::try_from(u32::from(*num)) {
                    let _inserted = files.insert(FileIndex::from(idx));
                }
            }
            selected_per_rule.push(SelectedRuleFiles { files });
        }
        selected_per_rule
    }

    /// Resolves [`ProjectRoot`] check state for disk versus in-memory requests.
    fn resolve_root_check(&self, listed: &ListedSlot) -> ProjectRoot {
        if listed.disk_access == DiskAccess::GivenOnly {
            return ProjectRoot::Usable;
        }
        match self.corpus_root(&listed.root) {
            RootState::Usable => ProjectRoot::Usable,
            RootState::NotADirectory => {
                ProjectRoot::Refused(ToolMessage::from(ROOT_NOT_DIR_MESSAGE.to_owned()))
            }
            RootState::Unavailable(reason) => {
                ProjectRoot::Refused(ToolMessage::from(String::from(reason)))
            }
        }
    }

    /// Reads one deferred on-disk file when a worker visits it, counting and timing the read,
    /// verifying its post-read stamp against admission uniformly across cache modes, and computing
    /// its content digest in parallel when cross-file rules require lazy-read verification.
    fn read_shard_file_on_disk(
        &self,
        root: &RootPath,
        held: &HeldFile,
        file_index: FileIndex,
        record_digest: DigestRecording,
    ) -> DiskShardRead {
        match (&held.source, &held.failure) {
            (HeldSource::OnDisk { entry, .. }, None) => {
                let read_res = self.observer_host().read_entry(
                    root,
                    CorpusEntry::from(entry),
                    ReadMeasurement::Measured,
                );
                let (outcome, digest) = match read_res {
                    Ok(version) => match stamp_matches(entry, &version.stamp) {
                        StampMatch::Matched => {
                            let digest = match record_digest {
                                DigestRecording::Record => {
                                    let content = self
                                        .observer_host()
                                        .digest_bytes(EncodedSlice(version.bytes.as_ref()));
                                    Some(WorkerFileDigest {
                                        file_index,
                                        content,
                                    })
                                }
                                DigestRecording::Skip => None,
                            };
                            (OnDiskReadOutcome::Read(version), digest)
                        }
                        StampMatch::Changed => (
                            OnDiskReadOutcome::Failed(HeldReadFailure {
                                kind: ReadFailureKind::Unstable,
                                reason: InputReadFailure::from(
                                    CHANGED_WHILE_READING_MESSAGE.to_owned(),
                                ),
                            }),
                            None,
                        ),
                    },
                    Err(err) => (
                        OnDiskReadOutcome::Failed(corpus_error_to_held_failure(err)),
                        None,
                    ),
                };
                DiskShardRead {
                    outcome,
                    reads: Count::from(1_usize),
                    digest,
                }
            }
            _ => DiskShardRead {
                outcome: OnDiskReadOutcome::NotNeeded,
                reads: Count::from(0_usize),
                digest: None,
            },
        }
    }
}

/// Completed deferred disk-read result returned by [`PipelineService::read_shard_file_on_disk`].
struct DiskShardRead {
    /// Post-read outcome (bytes, failure, or not needed).
    outcome: OnDiskReadOutcome,
    /// Number of physical disk reads attempted (`0` or `1`).
    reads: Count,
    /// Optional content digest computed when closed cross-file rules require verification.
    digest: Option<WorkerFileDigest>,
}

/// Outcome of attempting an on-demand worker read for a deferred disk source.
enum OnDiskReadOutcome {
    /// Source was already resident or failed during admission.
    NotNeeded,
    /// Deferred disk source was read and verified at scan time.
    Read(FileVersion),
    /// Deferred disk source failed or became unstable at scan time.
    Failed(HeldReadFailure),
}

/// Adds one worker's `ScanWorkers::open` requirement counters into `counters`.
fn add_open_counters(counters: &mut BatchCounters, open: OpenCounters) {
    counters.requirement_programs = Count::from(
        usize::from(counters.requirement_programs)
            .saturating_add(usize::from(open.requirement_programs)),
    );
    counters.requirement_bindings = Count::from(
        usize::from(counters.requirement_bindings)
            .saturating_add(usize::from(open.requirement_bindings)),
    );
    counters.bound_proofs = Count::from(
        usize::from(counters.bound_proofs).saturating_add(usize::from(open.bound_proofs)),
    );
}

/// Returns the sorted, deduplicated project inventory honoring [`ClosedInventory::Listed`]
/// overrides so downstream binary searches over the inventory always succeed.
fn canonical_project_inventory<G>(slot: &AdmittedSlot<G>) -> Cow<'_, [FilePath]> {
    match &slot.listed.request.project_inputs.inventory {
        ClosedInventory::FromCorpus => Cow::Borrowed(slot.listed.paths.as_ref()),
        ClosedInventory::Listed(paths) => {
            let mut sorted = paths.as_ref().to_vec();
            sorted.sort();
            sorted.dedup();
            Cow::Owned(sorted)
        }
    }
}

/// Computes a deterministic 128-bit FNV-1a fingerprint matching language project dependency digests.
fn dependency_fingerprint_bytes(bytes: EncodedSlice<'_>) -> DependencyFingerprint {
    let mut hash = FNV1A_OFFSET_BASIS;
    for byte in bytes.0 {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    DependencyFingerprint::from(hash)
}

/// Computes whether a completed slot report is deterministic and eligible for cache publication.
fn slot_publish_eligibility(
    files: &[HeldFile],
    worker_failures: &BTreeMap<FileIndex, HeldReadFailure>,
    completeness: ObservationCompleteness,
    consulted_consistency: DependencyConsistency,
) -> PublishEligibility {
    let has_unstable_read = !worker_failures.is_empty()
        || files.iter().any(|held| {
            held.failure
                .as_ref()
                .is_some_and(|failure| failure.kind == ReadFailureKind::Unstable)
        });
    if has_unstable_read
        || completeness == ObservationCompleteness::UnrecordableSeen
        || consulted_consistency == DependencyConsistency::Inconsistent
    {
        PublishEligibility::SkipPublish
    } else {
        PublishEligibility::Publishable
    }
}

/// Groups cross-file `closed_rules` by their sorted selected file-index set, assigning each
/// distinct file set a deterministic [`RequestPlace`]. Rules whose globs select no files in a
/// non-empty corpus are skipped, while rules evaluated over an empty corpus (such as hosted-only
/// queries) still form a zero-file group.
fn group_cross_file_requests(
    closed_rules: &[ClosedRule],
    selected_per_rule: &[SelectedRuleFiles],
    rule_count: Count,
    corpus_files: Count,
) -> GroupedCrossFileRequests {
    let mut rule_requests = vec![RequestPlace::from(0_u32); usize::from(rule_count)];
    let mut cf_group_map: BTreeMap<CrossFileFileSet, usize> = BTreeMap::new();
    let mut cf_groups: Vec<CrossFileGroup> = Vec::new();
    for closed in closed_rules {
        let rule_idx = usize::from(closed.binding.0);
        let mut indices: Vec<FileIndex> = selected_per_rule
            .get(rule_idx)
            .map(|sel| sel.files.iter().copied().collect())
            .unwrap_or_default();
        indices.sort_unstable();
        if indices.is_empty() && usize::from(corpus_files) > 0_usize {
            continue;
        }
        let key = CrossFileFileSet(indices);
        let group_idx = if let Some(&existing) = cf_group_map.get(&key) {
            existing
        } else {
            let next = cf_groups.len();
            let place = RequestPlace::from(u32::try_from(next).unwrap_or(u32::MAX));
            let _prev = cf_group_map.insert(key.clone(), next);
            cf_groups.push(CrossFileGroup {
                files: key.0,
                rules: Vec::new(),
                place,
            });
            next
        };
        if let Some(group) = cf_groups.get_mut(group_idx) {
            group.rules.push(*closed);
            if let Some(req_slot) = rule_requests.get_mut(rule_idx) {
                *req_slot = group.place;
            }
        }
    }
    GroupedCrossFileRequests {
        rule_requests,
        groups: cf_groups,
    }
}

/// Returns the known source byte length of a held file before on-disk reading.
#[must_use = "compare the file byte length against the giant-file admission threshold"]
fn held_file_byte_length(held: &HeldFile) -> ByteLength {
    match &held.source {
        HeldSource::OnDisk { length, .. } => *length,
        HeldSource::Resident(bytes) => {
            ByteLength::from(u64::try_from(bytes.0.len()).unwrap_or(u64::MAX))
        }
        HeldSource::Unavailable => ByteLength::from(0_u64),
    }
}

/// Finds the most recently kept cache entry matching `scope_key`.
fn find_kept_scope_entry(scopes: &[KeptEntry], scope_key: KeptKey) -> Option<&KeptEntry> {
    scopes.iter().rev().find(|entry| entry.key == scope_key)
}

/// Builds per-group, per-pack borrowed [`LoadRule`] slices from owned rule groups.
fn collect_load_rules<'a>(owned_groups: &'a [OwnedRuleGroup<'a>]) -> Vec<Vec<Vec<LoadRule<'a>>>> {
    let mut per_group = Vec::with_capacity(owned_groups.len());
    for group in owned_groups {
        let mut per_pack = Vec::with_capacity(group.packs.len());
        for pack in &group.packs {
            let mut rules = Vec::with_capacity(pack.ids.len());
            for idx in 0_usize..pack.ids.len() {
                if let (Some(rule), Some(text), Some(params), Some(observes), Some(&ordinal)) = (
                    pack.ids.get(idx),
                    pack.texts.get(idx),
                    pack.params.get(idx),
                    pack.observes.get(idx),
                    pack.ordinals.get(idx),
                ) {
                    rules.push(LoadRule {
                        rule,
                        role: RuleRole::Emits,
                        text,
                        parameters: params.as_slice(),
                        observes: observes.as_slice(),
                        ordinal,
                        tables: &[],
                    });
                }
            }
            per_pack.push(rules);
        }
        per_group.push(per_pack);
    }
    per_group
}

/// Builds per-group borrowed [`LoadPack`] slices referencing `per_group_pack_rules`.
fn collect_load_packs<'a>(
    owned_groups: &'a [OwnedRuleGroup<'a>],
    per_group_pack_rules: &'a [Vec<Vec<LoadRule<'a>>>],
) -> Vec<Vec<LoadPack<'a>>> {
    let mut per_group = Vec::with_capacity(owned_groups.len());
    for (group, rules_by_pack) in owned_groups.iter().zip(per_group_pack_rules.iter()) {
        let mut packs = Vec::with_capacity(group.packs.len());
        for (pack, rules) in group.packs.iter().zip(rules_by_pack.iter()) {
            packs.push(LoadPack {
                modules: &pack.modules,
                rules: rules.as_slice(),
            });
        }
        per_group.push(packs);
    }
    per_group
}

/// Builds top-level borrowed [`LoadGroup`] slices referencing `per_group_packs`.
fn collect_load_groups<'a>(
    owned_groups: &'a [OwnedRuleGroup<'a>],
    per_group_packs: &'a [Vec<LoadPack<'a>>],
    linked_languages: &'a [LinkedLanguage],
) -> Vec<LoadGroup<'a>> {
    let mut groups = Vec::with_capacity(owned_groups.len());
    for (group, packs) in owned_groups.iter().zip(per_group_packs.iter()) {
        groups.push(LoadGroup {
            packs: packs.as_slice(),
            hosted: group.hosted,
            languages: linked_languages,
        });
    }
    groups
}

/// Collects routing byte lengths for every admitted slot file.
fn collect_route_file_lengths(files: &[HeldFile]) -> Vec<RouteFileLength> {
    let mut lengths = Vec::with_capacity(files.len());
    for file in files {
        lengths.push(RouteFileLength(held_file_byte_length(file)));
    }
    lengths
}

/// Sorts and deduplicates unread entries deterministically by path.
fn sort_and_dedup_unread(unread: &mut Vec<Unread>) {
    unread.sort_by(|left, right| left.path.cmp(&right.path));
    unread.dedup();
}

/// Zero-generic owner-thread probe executed by [`BatchServicePort::verify_scheduler`].
const fn verify_owner_probe() {}

/// Zero-generic worker-slot probe executed by [`BatchServicePort::verify_scheduler`].
const fn verify_spread_probe(_job: JobNumber, item: JobNumber) -> JobNumber {
    item
}

impl<S, R> From<&SelectedScheduler<S, R>> for SchedulerVerification<PipelineError>
where
    S: Deref<Target: SchedulerOutboundPort>,
    R: Deref<Target: SchedulerOutboundPort>,
{
    /// Check both the owner and worker paths without creating a language graph.
    fn from(scheduler: &SelectedScheduler<S, R>) -> Self {
        Self((|| {
            let probe_jobs = ScheduledJobs(vec![JobNumber::from(0_u32)]);
            let owner_res = match scheduler {
                SelectedScheduler::Sequential(sched) => {
                    <<S as Deref>::Target as SchedulerOutboundPort>::OwnerSession::from((
                        &**sched,
                        verify_owner_probe,
                    ))
                    .on_owner()
                }
                SelectedScheduler::Rayon(sched) => {
                    <<R as Deref>::Target as SchedulerOutboundPort>::OwnerSession::from((
                        &**sched,
                        verify_owner_probe,
                    ))
                    .on_owner()
                }
                SelectedScheduler::Unavailable(reason) => Err(SchedulerError::Unavailable {
                    reason: reason.clone(),
                }),
            };
            if let Err(err) = owner_res {
                return Err(PipelineError::Execution {
                    reason: Message::from(err.to_string()),
                });
            }
            let spread_res = match scheduler {
                SelectedScheduler::Sequential(sched) => {
                    <<S as Deref>::Target as SchedulerOutboundPort>::SpreadSession::from((
                        &**sched,
                        verify_spread_probe,
                    ))
                    .spread(probe_jobs)
                }
                SelectedScheduler::Rayon(sched) => {
                    <<R as Deref>::Target as SchedulerOutboundPort>::SpreadSession::from((
                        &**sched,
                        verify_spread_probe,
                    ))
                    .spread(probe_jobs)
                }
                SelectedScheduler::Unavailable(reason) => Err(SchedulerError::Unavailable {
                    reason: reason.clone(),
                }),
            };
            match spread_res {
                Ok(spread) if spread.values == [JobNumber::from(0_u32)] => Ok(()),
                Ok(_) => Err(PipelineError::Execution {
                    reason: Message::from(MISSING_RESULT_MESSAGE),
                }),
                Err(err) => Err(PipelineError::Execution {
                    reason: Message::from(err.to_string()),
                }),
            }
        })())
    }
}
