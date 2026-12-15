//! Plain data types, bounded session cache, and closed instrumentation vocabulary for the query
//! execution pipeline.
use super::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, OUTCOME_CORRUPT, OUTCOME_EPOCH_COMPLETE, OUTCOME_FOUND,
    OUTCOME_MISSING, OUTCOME_REFUSED, POINT_QUERY, POINT_QUERY_ADMIT, POINT_QUERY_CROSS_FILE,
    POINT_QUERY_DECODE, POINT_QUERY_GLOBS, POINT_QUERY_JOB, POINT_QUERY_KEEP, POINT_QUERY_KEPT,
    POINT_QUERY_LOAD, POINT_QUERY_READ, POINT_QUERY_ROUTE, PORT_CORPUS, PORT_LANGUAGE, PORT_MEMORY,
    PORT_SCHEDULER, PORT_STORE,
};
use super::errors::PipelineError;
use crate::domain::admit::types::{
    AdmittedRuleSpec, HostRelation, ObservationBinding, ParameterValue, QueryApplicability,
    ResolvedSourceLanguage, SlotIndex, SourceLanguage,
};
use crate::domain::answer_codec::types::{
    ContentDigest, DigestKey, ExecutableFlagTag, FileModeBits, ScopeRuleSeed,
};
use crate::domain::decode::concepts::batch_decode::types::FileOutcomes;
use crate::domain::decode::types::{EmittedRow, Skipped, Unknown};
use crate::domain::route::types::{ByteLength, FileIndex, OverlayEntry, SourceText};
use crate::outbound::cache::types::{KeptKey, ScopeIndex};
use crate::outbound::corpus::types::{
    CorpusListing, FileExecutable, OwnedCorpusEntry, ProjectAuthorityInputs, ReadFailure,
};
use crate::outbound::path_globs::types::{Glob, SortedPaths};
use crate::outbound::query_headings::types::Message;
use crate::outbound::session_report::types::SessionFailureReason;
use core::fmt::{Display, Formatter, Result as FmtResult};
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_engine::{
    CrossFileAnswer, ExecutablePermission as EngineExecutable, Handover, InputReadFailure,
    OpenCounters, ScanCounters, ScreenRequirements,
};
use ryo_language::{
    EntryObservation, FilePath, GivenProjectInventory, ObservedEntryState, ProjectSearchScope,
    RootPath,
};
use ryo_operators::ParameterName;
use ryo_plan::lower::types::{ContextObservation, RuleId};
use ryo_programs::Programs;
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::{CatalogIdentity, RyoQlQuery};
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Condvar, Mutex};

/// The outbound port named by an I/O failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Port {
    /// The repository corpus port.
    Corpus,
    /// A linked language provider port.
    Language,
    /// The host memory probe port.
    Memory,
    /// The worker scheduler port.
    Scheduler,
    /// The cache or findings store port.
    Store,
}

impl Display for Port {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Corpus => f.write_str(PORT_CORPUS),
            Self::Language => f.write_str(PORT_LANGUAGE),
            Self::Memory => f.write_str(PORT_MEMORY),
            Self::Scheduler => f.write_str(PORT_SCHEDULER),
            Self::Store => f.write_str(PORT_STORE),
        }
    }
}

/// One in-memory file source supplied directly or beside a disk corpus.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CaseSource {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Source file text.
    pub text: SourceText,
    /// Executable permission reported for this file.
    pub executable: FileExecutable,
}

/// Where a query request's source files come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Corpus {
    /// Sources held in memory.
    Given(Vec<CaseSource>),
    /// A disk listing over the request root.
    Disk(CorpusListing),
}

/// One named query rule inside a `QueryRequest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedQuery {
    /// Observation bindings consumed by this rule.
    pub observations: Vec<ObservationBinding>,
    /// Bundled RyoQL query text and modules.
    pub query: RyoQlQuery,
    /// When the rule applies relative to syntax recovery.
    pub applicability: QueryApplicability,
    /// Rule parameters keyed by parameter name.
    pub parameters: BTreeMap<ParameterName, ParameterValue>,
    /// Include path globs narrowing this rule.
    pub include: Vec<Glob>,
    /// Exclude path globs omitting paths from this rule.
    pub exclude: Vec<Glob>,
}

/// Record of a file that could not be read during corpus walking or reading.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unreadable {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Original failure reason.
    pub reason: ReadFailure,
}

/// Record of an unread file included in a [`QueryReport`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unread {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Original failure reason.
    pub reason: ReadFailure,
}

/// Policy controlling whether unclaimed non-code files are surfaced in [`QueryReport::unread`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnclaimedPolicy {
    /// Omit unclaimed files from `unread` (`QueryUseCase` / SDK).
    Ignore,
    /// Report unclaimed non-code files when a rule reads language relations (`RowsUseCase`).
    Report,
}

/// Output of [`super::interface::PipelineServicePort::execute_checked`] carrying both per-slot results and the
/// pre-publish gate check outcome.
#[derive(Debug)]
pub struct CheckedBatchResult<E2> {
    /// Completed reports or errors in original request order.
    pub results: Vec<Result<QueryReport, PipelineError>>,
    /// Result of the pre-publish gate closure (e.g. post-run memory budget check).
    pub publish_gate: Result<(), E2>,
}

/// One query execution request over a repository corpus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorpusQueryRequest {
    /// Independent authority and inventory for closed readers.
    pub project_inputs: ProjectAuthorityInputs,
    /// Supplied path kinds and completeness for given inventories.
    pub given_project_inventory: GivenProjectInventory,
    /// Active source language policy (`Recognized` or `Named`).
    pub source_language: SourceLanguage,
    /// Root folder that request paths are relative to.
    pub root: PathBuf,
    /// Project search scope for cross-file resolution.
    pub project_search_scope: ProjectSearchScope,
    /// Named query rules keyed by [`RuleId`].
    pub rules: BTreeMap<RuleId, NamedQuery>,
    /// Request-level path globs selecting candidate files.
    pub files: Vec<Glob>,
    /// Caller-supplied host relations and rows.
    pub hosted: Vec<HostRelation>,
    /// Source of repository files (`Given` or `Disk`).
    pub corpus: Corpus,
    /// Additional in-memory overlay files applied beside `corpus`.
    pub beside: Vec<CaseSource>,
}

/// One query request's completed answer report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryReport {
    /// Rows emitted by admitted rules.
    pub rows: Vec<EmittedRow>,
    /// Files that could not be read.
    pub unread: Vec<Unread>,
    /// Partial-evidence unknowns reported by rules.
    pub unknowns: Vec<Unknown>,
    /// Rules skipped on specific files.
    pub skipped: Vec<Skipped>,
}

/// One admitted rule/schema group cached across calls in [`SessionCache`].
#[derive(Debug)]
pub(crate) struct CachedAdmission {
    /// Digest key identifying the rule pack, host schema, and linked languages.
    pub(crate) key: DigestKey,
    /// Lowered shared programs for this compatible group.
    pub(crate) programs: Programs,
    /// Shared per-program screen requirements cache retained across calls.
    pub(crate) requirements: Arc<ScreenRequirements>,
}

/// Cached pair of loaded [`Programs`] and shared [`ScreenRequirements`] returned by
/// [`super::service::session_cache_get`].
#[derive(Debug)]
pub(crate) struct CachedProgramGroup {
    /// Lowered shared programs for this compatible group.
    pub(crate) programs: Programs,
    /// Shared per-program screen requirements cache.
    pub(crate) requirements: Arc<ScreenRequirements>,
}

/// One memoized [`CatalogIdentity`] content digest retained across calls in [`SessionCache`].
#[derive(Debug)]
pub(crate) struct CachedCatalogDigest {
    /// Stable value-based identity of the immutable module catalog.
    pub(crate) identity: CatalogIdentity,
    /// Deterministic length-prefixed content digest of `identity`.
    pub(crate) digest: ContentDigest,
}

/// Mutable LRU ring state guarded inside [`SessionCache`].
#[derive(Debug, Default)]
pub(crate) struct SessionCacheState {
    /// Retained admissions ordered least-recently-used first, bounded by
    /// [`super::constants::SESSION_CACHE`].
    pub(crate) entries: VecDeque<CachedAdmission>,
    /// Retained module catalog digests ordered least-recently-used first, bounded by
    /// [`super::constants::SESSION_CACHE`].
    pub(crate) catalog_digests: VecDeque<CachedCatalogDigest>,
}

/// Bounded in-session admission cache owned by [`super::interface::PipelineServicePort`].
#[derive(Debug, Default)]
pub(crate) struct SessionCache {
    /// Synchronized LRU cache state capped at [`super::constants::SESSION_CACHE`].
    pub(crate) state: Mutex<SessionCacheState>,
}

/// Closed vocabulary of pipeline measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryPoint {
    /// `query.query`: whole call.
    Query,
    /// `query.query.admit`: request admission.
    Admit,
    /// `query.query.globs`: glob compilation.
    Globs,
    /// `query.query.kept`: kept-run lookup.
    Kept,
    /// `query.query.load`: missing-group load envelope.
    Load,
    /// `query.query.route`: file weighting and shard packing.
    Route,
    /// `query.query.job`: worker shard job.
    Job,
    /// `query.query.read`: cold file read.
    Read,
    /// `query.query.cross_file`: cross-file evaluation.
    CrossFile,
    /// `query.query.keep`: kept-run publication.
    Keep,
    /// `query.query.decode`: answer decoding.
    Decode,
}

impl From<QueryPoint> for PointName {
    fn from(value: QueryPoint) -> Self {
        match value {
            QueryPoint::Query => const { instrumentation::point_literal(POINT_QUERY) },
            QueryPoint::Admit => const { instrumentation::point_literal(POINT_QUERY_ADMIT) },
            QueryPoint::Globs => const { instrumentation::point_literal(POINT_QUERY_GLOBS) },
            QueryPoint::Kept => const { instrumentation::point_literal(POINT_QUERY_KEPT) },
            QueryPoint::Load => const { instrumentation::point_literal(POINT_QUERY_LOAD) },
            QueryPoint::Route => const { instrumentation::point_literal(POINT_QUERY_ROUTE) },
            QueryPoint::Job => const { instrumentation::point_literal(POINT_QUERY_JOB) },
            QueryPoint::Read => const { instrumentation::point_literal(POINT_QUERY_READ) },
            QueryPoint::CrossFile => {
                const { instrumentation::point_literal(POINT_QUERY_CROSS_FILE) }
            }
            QueryPoint::Keep => const { instrumentation::point_literal(POINT_QUERY_KEEP) },
            QueryPoint::Decode => const { instrumentation::point_literal(POINT_QUERY_DECODE) },
        }
    }
}

/// Closed vocabulary of pipeline measurement count names mapped to `instrumentation::CountName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryCount {
    /// Input count (`rows_in`).
    RowsIn,
    /// Output count (`rows_out`).
    RowsOut,
}

impl From<QueryCount> for CountName {
    fn from(value: QueryCount) -> Self {
        match value {
            QueryCount::RowsIn => const { instrumentation::count_literal(COUNT_ROWS_IN) },
            QueryCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
}

/// Closed vocabulary of pipeline measurement outcomes mapped to `instrumentation::OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryOutcome {
    /// Completed nonempty epoch (`epoch_complete`).
    EpochComplete,
    /// Kept-run scope hit (`found`).
    Found,
    /// Kept-run scope miss (`missing`).
    Missing,
    /// Cached payload failed to decode (`corrupt`).
    Corrupt,
    /// Request, rule, or cache operation refused (`refused`).
    Refused,
}

impl From<QueryOutcome> for OutcomeName {
    fn from(value: QueryOutcome) -> Self {
        match value {
            QueryOutcome::EpochComplete => {
                const { instrumentation::outcome_literal(OUTCOME_EPOCH_COMPLETE) }
            }
            QueryOutcome::Found => const { instrumentation::outcome_literal(OUTCOME_FOUND) },
            QueryOutcome::Missing => const { instrumentation::outcome_literal(OUTCOME_MISSING) },
            QueryOutcome::Corrupt => const { instrumentation::outcome_literal(OUTCOME_CORRUPT) },
            QueryOutcome::Refused => const { instrumentation::outcome_literal(OUTCOME_REFUSED) },
        }
    }
}

/// Whether physical disk observation via `CorpusOutboundPort` is allowed for a request slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DiskAccess {
    /// Request reads from disk through `CorpusOutboundPort`.
    Permitted,
    /// Request is backed exclusively by in-memory `Given` sources.
    GivenOnly,
}

/// Distinguishes every read-failure variant so cache keys separate failure kinds and transient
/// unstable reads are never published.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadFailureKind {
    /// File was absent when read.
    Missing,
    /// File could not be opened or read cleanly.
    Unreadable,
    /// File changed concurrently during read (transient; report must not be cached).
    Unstable,
    /// File exceeded the maximum readable size.
    TooLarge,
}

/// Whether every physical disk observation made during a slot run was UTF-8 recordable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ObservationCompleteness {
    /// Every observed disk path was UTF-8 and recorded for hit-time re-validation.
    #[default]
    AllRecorded,
    /// At least one non-UTF-8 disk path was observed; the slot must not be cached.
    UnrecordableSeen,
}

/// Whether a finished slot report is sound to publish into the cross-run cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PublishEligibility {
    /// Report is deterministic and all external disk observations are recorded.
    Publishable,
    /// Report contains a transient unstable read or unrecordable observation.
    SkipPublish,
}

/// Recorded failure state for an unread effective file version.
pub(super) struct HeldReadFailure {
    /// Classification separating missing, unreadable, unstable, and oversized files.
    pub(super) kind: ReadFailureKind,
    /// Engine-compatible failure wording.
    pub(super) reason: InputReadFailure,
}

/// Owned file bytes retained across cache key derivation, scan, and cross-file execution.
pub(super) struct HeldBytes(pub(super) Vec<u8>);

/// Where a [`HeldFile`]'s bytes live between admission, per-file scanning, and cross-file location.
pub(super) enum HeldSource {
    /// Bytes held directly in memory (given sources and overlays).
    Resident(HeldBytes),
    /// Disk file read on demand by workers during scanning and lazily during cross-file location.
    OnDisk {
        /// Corpus entry (stamped or listed) handed to `CorpusOutboundPort::read`.
        entry: OwnedCorpusEntry,
        /// Observed byte length used for shard routing before reading file contents.
        length: ByteLength,
    },
    /// File could not be read or does not exist in a given-only corpus.
    Unavailable,
}

/// Whether a post-read file stamp agreed with the admission-time stamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StampMatch {
    /// Observed stamp matched admission (or no stamp was recorded).
    Matched,
    /// Observed stamp differed from admission.
    Changed,
}

/// Whether worker reads should compute per-file content digests for cross-file lazy verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DigestRecording {
    /// Compute and retain per-file content digests in parallel.
    Record,
    /// Skip content digesting when no cross-file rules are present.
    Skip,
}

/// Content digest computed in parallel by a worker when reading a deferred disk file.
pub(super) struct WorkerFileDigest {
    /// Canonical file index within the slot.
    pub(super) file_index: FileIndex,
    /// Content digest of the scanned file bytes for cross-file lazy read verification.
    pub(super) content: ContentDigest,
}

/// Worker-time read failure observed when streaming a [`HeldSource::OnDisk`] file during scanning.
pub(super) struct WorkerReadFailure {
    /// Canonical file index within the slot.
    pub(super) file_index: FileIndex,
    /// Recorded failure kind and engine-compatible reason.
    pub(super) failure: HeldReadFailure,
}

/// Snapshot of physical disk observations and cross-file lazy read failures recorded during one slot execution.
#[derive(Default)]
pub(super) struct RecordedObservations {
    /// Deterministic map of observed relative UTF-8 paths to their observed states.
    pub(super) entries: BTreeMap<FilePath, ObservedEntryState>,
    /// Whether any non-UTF-8 path or over-budget record was observed on disk.
    pub(super) completeness: ObservationCompleteness,
    /// Cross-file lazy on-disk read failures and digest mismatches merged into slot unread/eligibility.
    pub(super) read_failures: BTreeMap<FileIndex, HeldReadFailure>,
}

/// Thread-safe recorder capturing every physical disk `observe_entry` probe made during a slot.
#[derive(Default)]
pub(super) struct DiskObservationLog {
    /// Synchronized observation state.
    pub(super) inner: Mutex<RecordedObservations>,
}

/// Finalized observation snapshot extracted after a slot finishes executing.
pub(super) struct FinishedObservations {
    /// Deterministic sorted list of observed `(path, state)` pairs.
    pub(super) entries: Vec<EntryObservation>,
    /// Whether all disk observations were recordable.
    pub(super) completeness: ObservationCompleteness,
}

/// Per-request state collected during step 1 (inventory and canonical path ordering).
pub(super) struct ListedSlot {
    /// Original request slot index.
    pub(super) slot: ScopeIndex,
    /// Original request moved into execution.
    pub(super) request: CorpusQueryRequest,
    /// Validated UTF-8 root path.
    pub(super) root: RootPath,
    /// Canonical sorted, deduplicated effective paths after overlay merge.
    pub(super) paths: SortedPaths,
    /// Overlay files keyed by path (last writer wins).
    pub(super) overlays: BTreeMap<FilePath, OverlayEntry>,
    /// Whether files may be read from disk via `CorpusOutboundPort`.
    pub(super) disk_access: DiskAccess,
    /// Unread files reported during walk inventory.
    pub(super) walk_unread: Vec<Unread>,
    /// Stamped entries from disk walk when available.
    pub(super) walk_entries: BTreeMap<FilePath, OwnedCorpusEntry>,
}

/// Read state for one effective file version retained across cache lookup, scan, and cross-file.
pub(super) struct HeldFile {
    /// Repository-relative path.
    pub(super) path: FilePath,
    /// Resident bytes, deferred disk entry, or unavailable marker.
    pub(super) source: HeldSource,
    /// Failure record if reading failed during admission.
    pub(super) failure: Option<HeldReadFailure>,
    /// Effective executable permission for the engine.
    pub(super) executable: EngineExecutable,
    /// Native mode bits for cache key derivation.
    pub(super) mode_bits: FileModeBits,
    /// Executable tag (`0` = no, `1` = yes, `2` = unknown/unsupported).
    pub(super) executable_tag: ExecutableFlagTag,
    /// Content digest of resident bytes or deterministic stamp digest for deferred disk files.
    pub(super) content: ContentDigest,
}

/// Compiled include and exclude globs for one rule.
pub(super) struct RuleGlobs<G> {
    /// Rule-level include globs.
    pub(super) include: G,
    /// Rule-level exclude globs.
    pub(super) exclude: G,
}

/// Compiled request-level and per-rule globs for one admitted slot.
pub(super) struct CompiledSlotGlobs<G> {
    /// Request-level include glob filter.
    pub(super) request: G,
    /// Per-rule include and exclude glob filters.
    pub(super) rules: Vec<RuleGlobs<G>>,
}

/// Admitted runnable slot ready for cache lookup, rule loading, and scanning.
pub(super) struct AdmittedSlot<G> {
    /// Listed slot metadata.
    pub(super) listed: ListedSlot,
    /// Resolved target language mode.
    pub(super) source_language: ResolvedSourceLanguage,
    /// Validated host declarations.
    pub(super) hosted: Vec<HostedRelation>,
    /// Pure rule specs in deterministic `RuleId` order.
    pub(super) specs: Vec<AdmittedRuleSpec>,
    /// Pre-derived rule seeds shared between scope keying and admission keying.
    pub(super) rule_seeds: Vec<ScopeRuleSeed>,
    /// Resolved observation bindings per rule.
    pub(super) observations: Vec<Vec<ContextObservation>>,
    /// Compiled request-level include glob filter.
    pub(super) request_globs: G,
    /// Compiled per-rule include and exclude filters.
    pub(super) rule_globs: Vec<RuleGlobs<G>>,
    /// Retained effective file versions in canonical path order.
    pub(super) files: Vec<HeldFile>,
    /// Derived scope key for `CacheOutboundPort`.
    pub(super) scope_key: KeptKey,
}

/// Loaded rule group paired with its resident `Programs` and shared `ScreenRequirements`.
pub(super) struct LoadedGroupState {
    /// Loaded programs.
    pub(super) programs: Programs,
    /// Shared screen requirements cache passed to `ScanLoad`.
    pub(super) requirements: Arc<ScreenRequirements>,
}

/// Completed report plus cache-publication metadata for one executed slot.
pub(super) struct ExecutedSlotReport {
    /// Decoded query report prior to merging walk-time unread records.
    pub(super) report: QueryReport,
    /// Disk entry observations made during execution for hit-time re-validation.
    pub(super) observed_entries: Vec<EntryObservation>,
    /// Whether this report is sound to publish into the cross-run cache.
    pub(super) eligibility: PublishEligibility,
}

/// Accumulated batch counters merged into [`crate::outbound::session_report::types::RoundTally`].
#[derive(Default)]
pub(super) struct BatchCounters {
    /// Distinct programs count.
    pub(super) programs: Count,
    /// Distinct bindings count.
    pub(super) bindings: Count,
    /// Distinct sources count.
    pub(super) sources: Count,
    /// Physical reads count.
    pub(super) reads: Count,
    /// Lent files count.
    pub(super) files: Count,
    /// Skipped rule evaluations.
    pub(super) skipped: Count,
    /// Evaluated rules.
    pub(super) evaluated: Count,
    /// Productive rules.
    pub(super) productive: Count,
    /// Refused files.
    pub(super) refused_files: Count,
    /// Certified pairs.
    pub(super) certified: Count,
    /// Empty evaluations.
    pub(super) empty: Count,
    /// Literal positions.
    pub(super) literal_positions: Count,
    /// Distinct pairs.
    pub(super) distinct_pairs: Count,
    /// Visit projects.
    pub(super) visit_projects: Count,
    /// Step runs.
    pub(super) step_runs: Count,
    /// Nodes made.
    pub(super) nodes_made: Count,
    /// First-time requirement program derivations counted during `ScanWorkers::share`.
    pub(super) requirement_programs: Count,
    /// Prepared requirement bindings counted during `ScanWorkers::share`.
    pub(super) requirement_bindings: Count,
    /// Certified exact witness roots proved during `ScanWorkers::share`.
    pub(super) bound_proofs: Count,
    /// Cache read/publish failure reasons surfaced into `RoundTally::reasons`.
    pub(super) cache_reasons: BTreeMap<SessionFailureReason, Count>,
}

/// One pending slot awaiting `LoadOutboundPort::load` paired with its session cache key.
#[derive(Clone, Copy)]
pub(super) struct PendingAdmission {
    /// Zero-based index inside the pending slot slice.
    pub(super) pending_index: SlotIndex,
    /// Deterministic admission cache key.
    pub(super) cache_key: DigestKey,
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

/// Aggregated outcomes and worker handovers produced by parallel scan shards.
pub(super) struct ScanShardOutputs<S: WorkerTablesServicePort> {
    /// All per-file outcomes sorted by file index.
    pub(super) file_outcomes: Vec<FileOutcomes<S>>,
    /// Sealed worker handovers for cross-file evaluation.
    pub(super) handovers: Vec<Handover<S>>,
    /// Worker-time read failures observed when reading deferred disk files.
    pub(super) read_failures: BTreeMap<FileIndex, HeldReadFailure>,
    /// Per-file content digests computed in parallel by workers for cross-file read verification.
    pub(super) file_digests: BTreeMap<FileIndex, ContentDigest>,
}

/// Per-file and cross-file execution outputs decoded into a slot [`QueryReport`].
pub(super) struct ExecutedSlotOutputs<'a, S: WorkerTablesServicePort> {
    /// Ordered per-file outcomes from parallel scan shards.
    pub(super) file_outcomes: &'a [FileOutcomes<S>],
    /// Closed cross-file rule answers produced by the cross-file phase.
    pub(super) closed_answers: &'a [CrossFileAnswer<S>],
    /// Worker-time read failures observed when reading deferred disk files.
    pub(super) worker_failures: &'a BTreeMap<FileIndex, HeldReadFailure>,
}

/// The earliest failed scan in canonical file order, independent of worker scheduling.
pub(super) struct WorkerScanFailure {
    /// Position in the slot's sorted file list.
    pub(super) file_index: FileIndex,
    /// The failing path and the engine's file-level diagnostic.
    pub(super) reason: Message,
}

/// Output of one worker batch: file outcomes, sealed handover, scan counters, and open counters.
pub(super) struct ShardWorkerResult<S: WorkerTablesServicePort> {
    /// Earliest failed scan in this worker batch. A failure invalidates the slot.
    pub(super) scan_failure: Option<WorkerScanFailure>,
    /// Per-file outcomes collected by this worker.
    pub(super) file_outcomes: Vec<FileOutcomes<S>>,
    /// Sealed worker handover.
    pub(super) handover: Handover<S>,
    /// Accumulated scan counters for this worker.
    pub(super) counters: ScanCounters,
    /// Preparation counters observed once on worker open.
    pub(super) open_counters: OpenCounters,
    /// Worker-time physical file reads performed for deferred disk sources.
    pub(super) reads: Count,
    /// Worker-time read failures observed for deferred disk sources.
    pub(super) read_failures: Vec<WorkerReadFailure>,
    /// Per-file content digests computed by this worker for cross-file read verification.
    pub(super) file_digests: Vec<WorkerFileDigest>,
}

/// Synchronized concurrency state for [`GiantFileGate`].
#[derive(Default)]
pub(super) struct GiantGateState {
    /// Number of workers currently expanding a giant file.
    pub(super) active: Count,
    /// Giant files deferred while all permits were occupied.
    pub(super) deferred: VecDeque<FileIndex>,
}

/// Bounded per-run admission gate capping concurrent expansion of giant files across workers
/// without blocking workers while normal files remain.
pub(super) struct GiantFileGate {
    /// Maximum concurrent workers allowed to expand giant files at once (always `>= 1`).
    pub(super) limit: Count,
    /// Fast lock-free count of queued deferred giant files to avoid mutex traffic on normal files.
    pub(super) deferred_count: AtomicUsize,
    /// Guarded active permit count and deferred giant-file queue.
    pub(super) state: Mutex<GiantGateState>,
    /// Condition variable signaled when a permit is released or the deferred queue empties.
    pub(super) ready: Condvar,
}

/// RAII concurrency permit returned by [`GiantFileGate`] that releases its slot on drop.
pub(super) struct GiantFilePermit<'g> {
    /// Owning per-run gate released when this permit leaves scope.
    pub(super) gate: &'g GiantFileGate,
}

/// Deferred giant file paired with the concurrency permit acquired to scan it.
pub(super) struct AdmittedGiantFile<'g> {
    /// Canonical file index popped from the deferred giant-file queue.
    pub(super) file_index: FileIndex,
    /// RAII permit held for the duration of scanning `file_index`.
    pub(super) permit: GiantFilePermit<'g>,
}
