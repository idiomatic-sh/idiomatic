//! Plain data types, bounded session cache, and closed instrumentation vocabulary for the query
//! execution pipeline.
use super::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, OUTCOME_CORRUPT, OUTCOME_EPOCH_COMPLETE, OUTCOME_FOUND,
    OUTCOME_MISSING, OUTCOME_REFUSED, POINT_QUERY, POINT_QUERY_ADMIT, POINT_QUERY_CROSS_FILE,
    POINT_QUERY_DECODE, POINT_QUERY_GLOBS, POINT_QUERY_JOB, POINT_QUERY_KEEP, POINT_QUERY_KEPT,
    POINT_QUERY_LOAD, POINT_QUERY_READ, POINT_QUERY_ROUTE, PORT_CORPUS, PORT_MEMORY,
};
use crate::domain::admit::types::{
    AdmittedRuleSpec, HostRelation, ObservationBinding, ParameterValue, QueryApplicability,
    ResolvedSourceLanguage, SlotIndex, SourceLanguage,
};
use crate::domain::answer_codec::types::{
    ContentDigest, DigestKey, ExecutableFlagTag, FileModeBits, ScopeRuleSeed,
};
use crate::domain::decode::concepts::batch_decode::types::FileOutcomes;
use crate::domain::decode::types::DecodedAnswer;
use crate::domain::route::types::{ByteLength, FileIndex, OverlayEntry, Shard, SourceText};
use crate::outbound::cache::types::{KeptKey, ScopeIndex};
use crate::outbound::corpus::types::{
    CorpusListing, FileExecutable, OwnedCorpusEntry, ProjectAuthorityInputs, ReadFailure,
};
use crate::outbound::path_globs::types::{Glob, SortedPaths};
use crate::outbound::query_headings::types::Message;
use crate::outbound::scheduler::types::SelectedScheduler;
use crate::outbound::session_report::types::{RoundTally, SessionFailureReason};
use core::fmt::{Display, Formatter, Result as FmtResult};
use core::ops::{Deref, DerefMut};
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_engine::answers::types::RowKeeping;
use ryo_engine::cross_file::types::Handover;
use ryo_engine::scan::concepts::file_relations::types::CatalogSnapshot;
use ryo_engine::scan::types::{
    ExecutablePermission as EngineExecutable, InputReadFailure, OpenCounters, ScanCounters,
};
use ryo_engine::screen::types::ScreenRequirements;
use ryo_language::author::types::{
    EntryObservation, FilePath, GivenProjectInventory, ObservedEntryState, ProjectDependency,
    ProjectSearchScope, RootPath,
};
use ryo_operators::operands::types::ParameterName;
use ryo_plan::lower::schema::RuleId;
use ryo_programs::load::types::Programs;
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::ryo_ql_syntax::schema::{CatalogIdentity, RyoQlQuery};
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Condvar, Mutex};

/// The outbound port named by an I/O failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Port {
    /// The repository corpus port.
    Corpus,
    /// The host memory probe port.
    Memory,
}

impl Display for Port {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Corpus => f.write_str(PORT_CORPUS),
            Self::Memory => f.write_str(PORT_MEMORY),
        }
    }
}

/// One in-memory file source supplied directly or beside a disk corpus.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CaseSource {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Source file text.
    pub text: SourceText,
    /// Executable permission reported for this file.
    pub executable: FileExecutable,
}

/// Where a query request's source files come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Corpus {
    /// Sources held in memory.
    Given(Vec<CaseSource>),
    /// A disk listing over the request root.
    Disk(CorpusListing),
}

/// One named query rule inside a `QueryRequest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NamedQuery {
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

/// Record of an unread file included in a [`PipelineReport`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Unread {
    /// Repository-relative file path.
    pub path: FilePath,
    /// Original failure reason.
    pub reason: ReadFailure,
}

/// Policy controlling whether unclaimed non-code files are surfaced in [`PipelineReport::unread`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnclaimedPolicy {
    /// Omit unclaimed files from `unread` (`QueryUseCase` / SDK).
    Ignore,
    /// Report unclaimed non-code files when a rule reads language relations (`RowsUseCase`).
    Report,
}

/// Linked language selection for [`super::interface::PipelineServicePort::build_source_words`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum SourceWordsLanguage {
    /// Classifier bound to a specific linked language number.
    Language(ryo_language::connection::concepts::language_port::types::LanguageNumber),
    /// Default fallback classifier when no linked language is selected.
    #[default]
    Fallback,
}

/// Ordered batch of pipeline query requests passed to
/// [`super::interface::CheckedPipelineServicePort::execute_checked`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CorpusQueryRequests(pub Vec<CorpusQueryRequest>);

impl Deref for CorpusQueryRequests {
    type Target = Vec<CorpusQueryRequest>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for CorpusQueryRequests {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<CorpusQueryRequest>> for CorpusQueryRequests {
    fn from(value: Vec<CorpusQueryRequest>) -> Self {
        Self(value)
    }
}

impl From<CorpusQueryRequests> for Vec<CorpusQueryRequest> {
    fn from(value: CorpusQueryRequests) -> Self {
        value.0
    }
}

impl IntoIterator for CorpusQueryRequests {
    type Item = CorpusQueryRequest;
    type IntoIter = std::vec::IntoIter<CorpusQueryRequest>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a CorpusQueryRequests {
    type Item = &'a CorpusQueryRequest;
    type IntoIter = core::slice::Iter<'a, CorpusQueryRequest>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Output of [`super::interface::CheckedPipelineServicePort::execute_checked`] carrying both per-slot results and the
/// pre-publish gate check outcome.
#[derive(Debug)]
pub(crate) struct CheckedBatchResult<E1, E2> {
    /// Completed reports or errors in original request order.
    pub results: Vec<Result<PipelineReport, E1>>,
    /// Result of the pre-publish gate closure (e.g. post-run memory budget check).
    pub publish_gate: Result<(), E2>,
    /// Per-round execution and refusal counters collected for this batch.
    pub round_tally: RoundTally,
}

/// One query execution request over a repository corpus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CorpusQueryRequest {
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
    /// Per-request duplicate-key retention override (defaults to pipeline `row_keeping` when `None`).
    pub row_keeping: Option<RowKeeping>,
    /// Per-request unclaimed-file policy override (defaults to pipeline `unclaimed_policy` when `None`).
    pub unclaimed: Option<UnclaimedPolicy>,
}

/// One query request's completed answer report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PipelineReport {
    /// Decoded rows, skipped rules, and partial-evidence unknowns.
    pub decoded: DecodedAnswer,
    /// Files that could not be read.
    pub unread: Vec<Unread>,
}

/// One admitted rule/schema group cached across calls in [`SessionCacheState`].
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
/// `session_state_get`.
#[derive(Debug)]
pub(crate) struct CachedProgramGroup {
    /// Lowered shared programs for this compatible group.
    pub(crate) programs: Programs,
    /// Shared per-program screen requirements cache.
    pub(crate) requirements: Arc<ScreenRequirements>,
}

/// One memoized [`CatalogIdentity`] content digest retained across calls in [`SessionCacheState`].
#[derive(Debug)]
pub(crate) struct CachedCatalogDigest {
    /// Stable value-based identity of the immutable module catalog.
    pub(crate) identity: CatalogIdentity,
    /// Deterministic length-prefixed content digest of `identity`.
    pub(crate) digest: ContentDigest,
}

/// Mutable LRU ring state guarded inside [`super::service::PipelineService`].
#[derive(Debug, Default)]
pub(crate) struct SessionCacheState {
    /// Retained admissions ordered least-recently-used first, bounded by
    /// [`super::constants::SESSION_CACHE`].
    pub(crate) entries: VecDeque<CachedAdmission>,
    /// Retained module catalog digests ordered least-recently-used first, bounded by
    /// [`super::constants::SESSION_CACHE`].
    pub(crate) catalog_digests: VecDeque<CachedCatalogDigest>,
}

/// Closed vocabulary of pipeline measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum QueryPoint {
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
pub(crate) enum QueryCount {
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
pub(crate) enum QueryOutcome {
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
pub(crate) enum DiskAccess {
    /// Request reads from disk through `CorpusOutboundPort`.
    Permitted,
    /// Request is backed exclusively by in-memory `Given` sources.
    GivenOnly,
}

/// Distinguishes every read-failure variant so cache keys separate failure kinds and transient
/// unstable reads are never published.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadFailureKind {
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
pub(crate) enum ObservationCompleteness {
    /// Every observed disk path was UTF-8 and recorded for hit-time re-validation.
    #[default]
    AllRecorded,
    /// At least one non-UTF-8 disk path was observed; the slot must not be cached.
    UnrecordableSeen,
}

/// Whether a finished slot report is sound to publish into the cross-run cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PublishEligibility {
    /// Report is deterministic and all external disk observations are recorded.
    Publishable,
    /// Report contains a transient unstable read or unrecordable observation.
    SkipPublish,
}

/// Recorded failure state for an unread effective file version.
pub(crate) struct HeldReadFailure {
    /// Classification separating missing, unreadable, unstable, and oversized files.
    pub kind: ReadFailureKind,
    /// Engine-compatible failure wording.
    pub reason: InputReadFailure,
}

/// Owned file bytes retained across cache key derivation, scan, and cross-file execution.
pub(crate) struct HeldBytes(pub Vec<u8>);

/// Where a [`HeldFile`]'s bytes live between admission, per-file scanning, and cross-file location.
pub(crate) enum HeldSource {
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

/// Bounded in-session LRU cache holding at most [`super::constants::SESSION_CACHE`] admitted program groups.
pub(super) struct SessionCache {
    /// Synchronized LRU admission and catalog digest cache state.
    pub(super) entries: Mutex<SessionCacheState>,
}

/// Bounded per-slot physical disk observation log capped at [`super::constants::DISK_OBSERVATION_LOG`].
pub(super) struct DiskObservationLog {
    /// Synchronized observation and read-failure state for one slot.
    pub(super) inner: Mutex<RecordedObservations>,
}

/// Bounded per-slot scan shard queue capped at [`super::constants::MAX_SCAN_SHARDS`].
pub(super) struct MaxScanShards {
    /// Shared FIFO queue of routed scan shards drained across workers.
    pub(super) queue: Mutex<VecDeque<Shard>>,
}

/// Bounded per-slot giant-file concurrency gate capped at [`super::constants::MAX_CONCURRENT_GIANT_FILES`].
pub(super) struct MaxConcurrentGiantFiles {
    /// Active giant-file permit count and deferred giant-file queue.
    pub(super) state: Mutex<GiantGateState>,
    /// Condition variable waking workers draining deferred giant files.
    pub(super) ready: Condvar,
    /// Atomic count of deferred giant files waiting in `state`.
    pub(super) deferred: AtomicUsize,
}

/// Per-request state collected during step 1 (inventory and canonical path ordering).
pub(crate) struct ListedSlot {
    /// Original request slot index.
    pub slot: ScopeIndex,
    /// Original request moved into execution.
    pub request: CorpusQueryRequest,
    /// Validated UTF-8 root path.
    pub root: RootPath,
    /// Canonical sorted, deduplicated effective paths after overlay merge.
    pub paths: SortedPaths,
    /// Overlay files keyed by path (last writer wins).
    pub overlays: BTreeMap<FilePath, OverlayEntry>,
    /// Whether files may be read from disk via `CorpusOutboundPort`.
    pub disk_access: DiskAccess,
    /// Unread files reported during walk inventory.
    pub walk_unread: Vec<Unread>,
    /// Stamped entries from disk walk when available.
    pub walk_entries: BTreeMap<FilePath, OwnedCorpusEntry>,
}

/// Read state for one effective file version retained across cache lookup, scan, and cross-file.
pub(crate) struct HeldFile {
    /// Repository-relative path.
    pub path: FilePath,
    /// Resident bytes, deferred disk entry, or unavailable marker.
    pub source: HeldSource,
    /// Failure record if reading failed during admission.
    pub failure: Option<HeldReadFailure>,
    /// Effective executable permission for the engine.
    pub executable: EngineExecutable,
    /// Native mode bits for cache key derivation.
    pub mode_bits: FileModeBits,
    /// Executable tag (`0` = no, `1` = yes, `2` = unknown/unsupported).
    pub executable_tag: ExecutableFlagTag,
    /// Content digest of resident bytes or deterministic stamp digest for deferred disk files.
    pub content: ContentDigest,
}

/// Compiled include and exclude globs for one rule.
pub(crate) struct RuleGlobs<G> {
    /// Rule-level include globs.
    pub include: G,
    /// Rule-level exclude globs.
    pub exclude: G,
}

/// Compiled request-level and per-rule globs for one admitted slot.
pub(super) struct CompiledSlotGlobs<G> {
    /// Request-level include glob filter.
    pub(super) request: G,
    /// Per-rule include and exclude glob filters.
    pub(super) rules: Vec<RuleGlobs<G>>,
}

/// Admitted runnable slot ready for cache lookup, rule loading, and scanning.
pub(crate) struct AdmittedSlot<G> {
    /// Listed slot metadata.
    pub listed: ListedSlot,
    /// Resolved target language mode.
    pub source_language: ResolvedSourceLanguage,
    /// Validated host declarations.
    pub hosted: Vec<HostedRelation>,
    /// Pure rule specs in deterministic `RuleId` order.
    pub specs: Vec<AdmittedRuleSpec>,
    /// Pre-derived rule seeds shared between scope keying and admission keying.
    pub rule_seeds: Vec<ScopeRuleSeed>,
    /// Resolved observation bindings per rule.
    pub observations: crate::domain::admit::types::ResolvedObservations,
    /// Compiled request-level include glob filter.
    pub request_globs: G,
    /// Compiled per-rule include and exclude filters.
    pub rule_globs: Vec<RuleGlobs<G>>,
    /// Retained effective file versions in canonical path order.
    pub files: Vec<HeldFile>,
    /// Derived scope key for `CacheOutboundPort`.
    pub scope_key: KeptKey,
}

/// Loaded rule group paired with its resident `Programs` and shared `ScreenRequirements`.
pub(crate) struct LoadedGroupState {
    /// Loaded programs.
    pub programs: Programs,
    /// Shared screen requirements cache passed to `ScanLoad`.
    pub requirements: Arc<ScreenRequirements>,
}

/// Completed report plus cache-publication metadata for one executed slot.
pub(crate) struct ExecutedSlotReport {
    /// Decoded pipeline report prior to merging walk-time unread records.
    pub report: PipelineReport,
    /// Disk entry observations made during execution for hit-time re-validation.
    pub observed_entries: Vec<EntryObservation>,
    /// Consulted project dependencies validated on cache hit.
    pub consulted_dependencies: Vec<ProjectDependency>,
    /// Whether this report is sound to publish into the cross-run cache.
    pub eligibility: PublishEligibility,
}

/// Accumulated batch counters merged into [`crate::outbound::session_report::types::RoundTally`].
#[derive(Default)]
pub(crate) struct BatchCounters {
    /// Distinct programs count.
    pub programs: Count,
    /// Distinct bindings count.
    pub bindings: Count,
    /// Distinct sources count.
    pub sources: Count,
    /// Physical reads count.
    pub reads: Count,
    /// Lent files count.
    pub files: Count,
    /// Skipped rule evaluations.
    pub skipped: Count,
    /// Evaluated rules.
    pub evaluated: Count,
    /// Productive rules.
    pub productive: Count,
    /// Refused files.
    pub refused_files: Count,
    /// Certified pairs.
    pub certified: Count,
    /// Empty evaluations.
    pub empty: Count,
    /// Literal positions.
    pub literal_positions: Count,
    /// Distinct pairs.
    pub distinct_pairs: Count,
    /// Visit projects.
    pub visit_projects: Count,
    /// Step runs.
    pub step_runs: Count,
    /// Nodes made.
    pub nodes_made: Count,
    /// First-time requirement program derivations counted during `ScanWorkers::share`.
    pub requirement_programs: Count,
    /// Prepared requirement bindings counted during `ScanWorkers::share`.
    pub requirement_bindings: Count,
    /// Certified exact witness roots proved during `ScanWorkers::share`.
    pub bound_proofs: Count,
    /// Cache read/publish failure reasons surfaced into `RoundTally::reasons`.
    pub cache_reasons: BTreeMap<SessionFailureReason, Count>,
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
    pub(super) file_outcomes: Vec<FileOutcomes<S::Answers>>,
    /// Sealed worker handovers for cross-file evaluation.
    pub(super) handovers: Vec<Handover<S>>,
    /// Worker-time read failures observed when reading deferred disk files.
    pub(super) read_failures: BTreeMap<FileIndex, HeldReadFailure>,
    /// Per-file content digests computed in parallel by workers for cross-file read verification.
    pub(super) file_digests: BTreeMap<FileIndex, ContentDigest>,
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
    pub(super) file_outcomes: Vec<FileOutcomes<S::Answers>>,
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

/// Domain services and captured relation metadata shared by one query pipeline session.
pub(crate) struct PipelineDomain<Ad, Ac, Ki, Bd, Rt, Ep, Cat> {
    /// Request admission and compatible-group partitioning.
    pub(crate) admit: Ad,
    /// Answer payload framing and scope/file key derivation.
    pub(crate) answer_codec: Ac,
    /// Rule/catalog/host/project key input hashing.
    pub(crate) key_inputs: Ki,
    /// Batched per-file and cross-file answer decoding.
    pub(crate) batch_decode: Bd,
    /// Overlay merging, shard packing, and request host table building.
    pub(crate) route: Rt,
    /// Language preparation, rule packing, slot scheduling, and shard routing.
    pub(crate) engine_plan: Ep,
    /// Static relation catalog for project scope and provenance queries.
    pub(crate) catalog: Cat,
    /// Pre-captured catalog metadata snapshot for scan vocabulary construction.
    pub(crate) catalog_snapshot: CatalogSnapshot,
}
/// Selected storage adapters (corpus, narrow slot-observer host, and cache) for static-dispatch wiring.
pub(crate) struct SelectedStorage<DiskCo, MemCo, DiscCa, MemCa, FileCa, ObsHost> {
    /// Selected repository file corpus adapter shared with `observer_host`.
    pub(crate) corpus: Arc<SelectedCorpus<DiskCo, MemCo>>,
    /// Narrow per-slot observer host bound only to `corpus` and `answer_codec`.
    pub(crate) observer_host: ObsHost,
    /// Selected cross-run cache adapter.
    pub(crate) cache: SelectedCache<DiscCa, MemCa, FileCa>,
}
/// Selected runtime adapters (session report, refusal, and scheduler) bundled for static-dispatch wiring.
pub(crate) struct SelectedRuntime<OffSr, LineSr, NodeSr, Rf, RfFn, SeqSh, RaySh> {
    /// Selected per-round tally reporter.
    pub(crate) session_report: SelectedSessionReport<OffSr, LineSr, NodeSr>,
    /// Selected refused-query attribution port or closure.
    pub(crate) refusal: SelectedRefusal<Rf, RfFn>,
    /// Selected worker scheduler.
    pub(crate) scheduler: SelectedScheduler<SeqSh, RaySh>,
}
/// Core non-dispatched engine and port collaborators passed to [`super::factory::new`].
pub(crate) struct CorePipelineParts<Cf, Sc, Lg, Ld, Pg> {
    /// Per-file scan engine.
    pub(crate) scan: Sc,
    /// Cross-file evaluation engine.
    pub(crate) cross_file: Cf,
    /// Linked languages port.
    pub(crate) language: Lg,
    /// Compatible-group rule loader.
    pub(crate) load: Ld,
    /// Path glob matcher.
    pub(crate) path_globs: Pg,
}
/// Collaborator ports and engine services owned by one pipeline session.
pub(crate) struct PipelineParts<Cf, Sc, Lg, Ld, Pg, Co, Ca, Sr, Rf, Sh> {
    /// Per-file scan engine.
    pub(crate) scan: Sc,
    /// Cross-file evaluation engine.
    pub(crate) cross_file: Cf,
    /// Linked languages port.
    pub(crate) language: Lg,
    /// Compatible-group rule loader.
    pub(crate) load: Ld,
    /// Repository file corpus.
    pub(crate) corpus: Co,
    /// Path glob matcher.
    pub(crate) path_globs: Pg,
    /// Cross-run cache port.
    pub(crate) cache: Ca,
    /// Per-round tally reporter.
    pub(crate) session_report: Sr,
    /// Refused-query attribution port.
    pub(crate) refusal: Rf,
    /// Worker scheduler.
    pub(crate) scheduler: Sh,
}
/// Synchronized concurrency state for giant-file admission bounding during parallel scan.
#[derive(Default)]
pub(super) struct GiantGateState {
    /// Number of workers currently expanding a giant file.
    pub(super) active: Count,
    /// Giant files deferred while all permits were occupied.
    pub(super) deferred: VecDeque<FileIndex>,
}
/// Static dispatch over the workflow's selected cache adapters without trait objects.
#[derive(Debug)]
pub(crate) enum SelectedCache<D, M, F> {
    /// Discard-only cache adapter.
    Discard(D),
    /// In-memory cache adapter.
    Memory(M),
    /// Persistent on-disk file cache adapter.
    File(F),
}
/// Static dispatch over the workflow's selected corpus adapters without trait objects.
#[derive(Debug)]
pub(crate) enum SelectedCorpus<I, M> {
    /// On-disk ignore-walked corpus adapter paired with its authoritative root path.
    Disk(I, RootPath),
    /// On-disk ignore-walked corpus template dynamically re-rooted to each request's `root`.
    DynamicDisk(I),
    /// In-memory corpus adapter.
    Memory(M),
}
/// Static dispatch over the workflow's selected session-report adapters without trait objects.
#[derive(Debug)]
pub(crate) enum SelectedSessionReport<O, C, N> {
    /// Silent no-op session reporter.
    Off(O),
    /// Cumulative check-session-line reporter.
    CheckSessionLine(C),
    /// Tracing node-counters event reporter.
    NodeCountersEvent(N),
}
/// Static dispatch between the default refusal port adapter and a caller-supplied refusal hook.
#[derive(Debug)]
pub(crate) enum SelectedRefusal<U, F> {
    /// Default unspanned refusal port adapter.
    Port(U),
    /// Caller-supplied refusal attribution closure.
    Custom(F),
}
