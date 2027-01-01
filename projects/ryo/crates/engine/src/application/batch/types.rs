//! Plain data types exchanged across `BatchServicePort` and scheduled batch workers.

use super::constants::{BATCH_MULTI_POINT, BATCH_SINGLE_POINT, WARM_CACHE_LOAD_POINT};
use super::errors::BatchError;
use crate::outbound::cache::types::{BatchToken, CacheDomainBounds, CacheOpenStatus};
use crate::outbound::scheduler::types::ScheduleEntry;
use instrumentation::PointName;
use ryo_language::{ByteSpan, Flag, SyntaxAcceptance};
use ryo_operators::compare::schema::{EvalHit, EvalProgram, ExtractProgram, ExtractedRow};
use ryo_operators::direct_match::schema::{DirectHit, DirectProgram, ExecutionProfile};
use std::collections::VecDeque;
use std::path::PathBuf;

/// Raw 32-byte pack fingerprint supplied to batch execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchDigest(pub(crate) [u8; 32]);

/// Zero-based index of one registered language provider inside the executing engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchLanguageIndex(pub(crate) usize);

/// Zero-based index of one file inside the active batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchFileIndex(pub(crate) usize);

/// Repository-relative UTF-8 path for one file processed in a batch.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchFilePath(pub(crate) String);

/// Raw source bytes for one file processed in a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchFileBytes(pub(crate) Vec<u8>);

/// Exact or estimated source byte length for one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchByteCount(pub(crate) u64);

/// Count of files accounted in batch execution counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchFileCount(pub(crate) usize);

/// Logical line count of a corpus file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchLineCount(pub(crate) u64);

/// Exact source byte length of a corpus file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchCorpusBytes(pub(crate) usize);

/// Caller-assigned pack rule ordinal used to remap Stage-1 and Stage-2 hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchRuleOrdinal(pub(crate) usize);

/// Reserved built-in `files` relation name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BuiltinFilesRelationName(pub(crate) Box<str>);

/// Reserved built-in `files` column name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BuiltinFilesColumnName(pub(crate) Box<str>);

/// Built-in `files` relation and column identifiers supplied by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchFilesSchemaNames {
    /// Reserved built-in relation name (`files`).
    pub(crate) files_relation: BuiltinFilesRelationName,
    /// Path column name (`path`).
    pub(crate) files_path_col: BuiltinFilesColumnName,
    /// Line count column name (`lines`).
    pub(crate) files_lines_col: BuiltinFilesColumnName,
    /// Byte length column name (`bytes`).
    pub(crate) files_bytes_col: BuiltinFilesColumnName,
}

/// Whether per-file evaluation records granular `ExecutionProfile` counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ProfileCapture {
    /// Execute quietly without collecting per-stage counters.
    Quiet,
    /// Collect granular execution counters per worker and merge them after the batch.
    Detailed,
}

/// Thread-local execution profile accumulator state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WorkerProfileState {
    /// Profiling disabled for this batch.
    Quiet,
    /// Active thread-local `ExecutionProfile`.
    Detailed(Box<ExecutionProfile>),
}

/// Pre-parse screening strategy enforced during Stage-1 execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ScreeningStrategy {
    /// Apply pre-parse screening gates before opening syntax trees.
    Screened,
    /// Open syntax trees unconditionally to collect full diagnostics.
    Diagnosed,
}

/// Whether one evaluated file came from live execution or warm-cache replay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum WorkerCacheOrigin {
    /// Evaluated live via `DirectMatchServicePort`.
    Live,
    /// Replayed directly from warm cache.
    Replayed,
}

/// Explicit warm-cache session handle passed into scheduled single-file workers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CacheSessionHandle {
    /// Warm caching is disabled for this batch.
    Disabled,
    /// Warm caching is active under `BatchToken`.
    Active(BatchToken),
}

/// Logical module path attached to one file inside a scheduled batch.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchFileModulePath(pub(crate) Box<str>);

/// Host file metadata stored inside a scheduled batch.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct BatchFileMeta {
    /// Raised when the host file has the executable permission bit set.
    pub(crate) meta_executable: Flag,
    /// Raised when the host file is readable; lowered when unreadable.
    pub(crate) meta_readable: Flag,
    /// Optional logical module path (empty when absent).
    pub(crate) meta_module: BatchFileModulePath,
}

/// One in-memory source entry stored inside a scheduled batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchInMemoryEntry {
    /// Repository-relative UTF-8 path.
    pub(crate) entry_path: BatchFilePath,
    /// Raw source bytes.
    pub(crate) entry_bytes: BatchFileBytes,
    /// Host file metadata forwarded into `FileContext` and warm-cache keys.
    pub(crate) entry_meta: BatchFileMeta,
}

/// One scheduled file item in a disk-backed batch (lazy disk read or in-memory override).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DiskWorkItem {
    /// Load bytes and host permission flags lazily from disk under `root`.
    OnDisk {
        /// Repository-relative UTF-8 path.
        path: BatchFilePath,
        /// Optional logical module path.
        module: BatchFileModulePath,
    },
    /// Evaluate caller-supplied in-memory bytes and metadata without touching disk.
    Override(BatchInMemoryEntry),
}

/// Input source list and delivery route for a scheduled single-file batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SingleWorkSource {
    /// Evaluate owned in-memory files and collect all findings in worker summaries.
    InMemory(Vec<BatchInMemoryEntry>),
    /// Load bounded source files lazily from disk under `root` (with optional in-memory overrides).
    Disk {
        /// Base directory joined with each relative file path.
        root: PathBuf,
        /// Ordered disk and override items.
        entries: Vec<DiskWorkItem>,
    },
    /// Load files on demand via the streaming loader and deliver hits to the streaming sink.
    Stream(Vec<BatchFilePath>),
}

/// Shared batch payload passed through `SchedulerOutboundPort<SingleWorkBatch>`.
#[derive(Clone, Debug)]
pub(crate) struct SingleWorkBatch {
    /// Compiled Stage-1 direct-match program.
    pub(crate) program: DirectProgram,
    /// Source list and delivery mode (`InMemory` vs `Stream`).
    pub(crate) source: SingleWorkSource,
    /// Active or disabled warm-cache handle.
    pub(crate) cache_session: CacheSessionHandle,
    /// Pre-parse screening strategy.
    pub(crate) screening: ScreeningStrategy,
    /// Profiling capture policy.
    pub(crate) capture: ProfileCapture,
}

/// Per-file payload retained inside worker records (omitted when streamed directly to sink).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RetainedSinglePayload {
    /// Findings and diagnostics were already delivered to the streaming sink.
    Streamed,
    /// Findings and diagnostics retained in memory for `BatchReport` assembly.
    Collected {
        /// Emitted hits for this file.
        hits: Vec<DirectHit>,
        /// Collected diagnostic spans for this file.
        diagnostics: Vec<ByteSpan>,
    },
}

/// Summary record produced by a worker for one completed single-file or streaming entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SingleWorkerRecord {
    /// Zero-based file index in the batch.
    pub(crate) index: BatchFileIndex,
    /// Repository-relative UTF-8 path.
    pub(crate) path: BatchFilePath,
    /// Honest syntax acceptance verdict.
    pub(crate) acceptance: SyntaxAcceptance,
    /// Live vs warm-cache replay origin.
    pub(crate) origin: WorkerCacheOrigin,
    /// Whether the source file was readable (`Flag::Lowered` when unreadable).
    pub(crate) readable: Flag,
    /// Retained hits/diagnostics for in-memory batches, or `Streamed` for streaming batches.
    pub(crate) payload: RetainedSinglePayload,
}

/// Earliest-error slot stored on a thread-local worker summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WorkerErrorSlot {
    /// No fatal error observed by this worker.
    Clear,
    /// First fatal error observed by this worker, paired with its file index.
    Failed {
        /// Original batch index of the failing file.
        index: BatchFileIndex,
        /// Fatal error that aborted this file.
        error: BatchError,
    },
}

/// Final output returned by one single-file/streaming worker thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SingleWorkerSummary {
    /// Completed per-file records from this worker.
    pub(crate) single_records: Vec<SingleWorkerRecord>,
    /// Thread-local execution profile accumulated by this worker.
    pub(crate) single_profile: WorkerProfileState,
    /// Earliest fatal error observed by this worker.
    pub(crate) single_error: WorkerErrorSlot,
    /// Whether this worker thread panicked.
    pub(crate) single_panicked: Flag,
}

/// Per-language compiled Stage-1 match and extraction executables bound into a unified batch.
#[derive(Clone, Debug)]
pub(crate) struct MultiLanguageSlot {
    /// Index into the engine's registered languages list.
    pub(crate) language_index: BatchLanguageIndex,
    /// Whether an ordinary Stage-1 match program is active for this language.
    pub(crate) has_match_program: Flag,
    /// Active Stage-1 match program (`empty_program` when extract/compare-only).
    pub(crate) match_program: DirectProgram,
    /// Mapping from local compiled Stage-1 match rule ordinal to caller pack ordinal.
    pub(crate) match_rule_ordinals: Box<[BatchRuleOrdinal]>,
    /// Whether Stage-1 summary extraction has at least one compiled clause for this language.
    pub(crate) has_extract: Flag,
    /// Compiled Stage-1 summary extraction program for this language.
    pub(crate) extract: ExtractProgram,
}

/// One extracted Stage-1 summary row tagged with its originating language slot index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaggedExtractedRow {
    /// Index into `MultiWorkBatch::languages` that produced `row`.
    pub(crate) slot_index: BatchLanguageIndex,
    /// Raw extracted summary row.
    pub(crate) row: ExtractedRow,
}

/// Shared batch payload passed through `SchedulerOutboundPort<MultiWorkBatch>`.
#[derive(Clone, Debug)]
pub(crate) struct MultiWorkBatch {
    /// Per-language compiled Stage-1 match and extraction slots evaluated per file.
    pub(crate) languages: Box<[MultiLanguageSlot]>,
    /// Source list and delivery mode (`InMemory` vs `Stream`).
    pub(crate) source: SingleWorkSource,
    /// Pre-parse screening strategy enforced on each language provider.
    pub(crate) screening: ScreeningStrategy,
    /// Profiling capture policy.
    pub(crate) multi_capture: ProfileCapture,
}

/// Summary record produced by a worker for one completed unified Stage-1 file entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MultiWorkerRecord {
    /// Zero-based file index in the batch.
    pub(crate) index: BatchFileIndex,
    /// Repository-relative UTF-8 path.
    pub(crate) path: BatchFilePath,
    /// Logical line count computed from raw source bytes.
    pub(crate) line_count: BatchLineCount,
    /// Exact source byte length.
    pub(crate) byte_len: BatchCorpusBytes,
    /// Honest syntax acceptance verdict across participating providers.
    pub(crate) acceptance: SyntaxAcceptance,
    /// Whether the source file was readable (`Flag::Lowered` when unreadable).
    pub(crate) readable: Flag,
    /// Diagnostic spans emitted exclusively by providers that returned `SyntaxAcceptance::Rejected`.
    pub(crate) rejected_diagnostics: Vec<ByteSpan>,
    /// Retained hits/diagnostics for in-memory runs, or `Streamed` when delivered to sink.
    pub(crate) payload: RetainedSinglePayload,
    /// Stage-1 summary rows extracted across participating languages (cleared when rejected).
    pub(crate) extracted_rows: Vec<TaggedExtractedRow>,
}

/// Final output returned by one unified Stage-1 worker thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MultiWorkerSummary {
    /// Completed Stage-1 per-file records from this worker.
    pub(crate) multi_records: Vec<MultiWorkerRecord>,
    /// Thread-local execution profile accumulated by this worker.
    pub(crate) multi_profile: WorkerProfileState,
    /// Earliest fatal error observed by this worker.
    pub(crate) multi_error: WorkerErrorSlot,
    /// Whether this worker thread panicked.
    pub(crate) multi_panicked: Flag,
}

/// Input source for a collected Stage-1 fast-path batch (in-memory or lazily read from disk).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BatchCollectSource {
    /// Evaluate owned in-memory files.
    InMemory(Vec<BatchInMemoryEntry>),
    /// Load bounded files lazily on demand from disk under `root` (with optional overrides).
    Disk {
        /// Base directory joined with each relative path.
        root: PathBuf,
        /// Ordered disk and override items.
        entries: Vec<DiskWorkItem>,
    },
}

/// Request executing a collected Stage-1 fast-path batch.
#[derive(Clone, Debug)]
pub(crate) struct BatchInMemoryRequest {
    /// Compiled Stage-1 direct-match program.
    pub(crate) in_mem_program: DirectProgram,
    /// Derived pack fingerprint before screening partition.
    pub(crate) in_mem_digest: BatchDigest,
    /// Validated hit-identity domain for warm cache verification.
    pub(crate) in_mem_domain: CacheDomainBounds,
    /// Ordered in-memory or disk files to evaluate.
    pub(crate) in_mem_source: BatchCollectSource,
    /// Profiling capture policy.
    pub(crate) in_mem_capture: ProfileCapture,
    /// Pre-parse screening strategy.
    pub(crate) in_mem_screening: ScreeningStrategy,
}

/// One file entry submitted to a streaming batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchStreamEntry {
    /// Repository-relative UTF-8 path.
    pub(crate) stream_path: BatchFilePath,
    /// Estimated source byte length for LPT scheduling and byte budgeting.
    pub(crate) estimated_len: BatchByteCount,
}

/// Request executing a streaming Stage-1 fast-path batch.
#[derive(Clone, Debug)]
pub(crate) struct BatchStreamRequest {
    /// Compiled Stage-1 direct-match program.
    pub(crate) stream_program: DirectProgram,
    /// Derived pack fingerprint before screening partition.
    pub(crate) stream_digest: BatchDigest,
    /// Validated hit-identity domain for warm cache verification.
    pub(crate) stream_domain: CacheDomainBounds,
    /// Ordered streaming file entries loaded on demand by workers.
    pub(crate) stream_entries: Vec<BatchStreamEntry>,
    /// Profiling capture policy.
    pub(crate) stream_capture: ProfileCapture,
    /// Pre-parse screening strategy.
    pub(crate) stream_screening: ScreeningStrategy,
}

/// Explicit accounting counters for a batch run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BatchSingleCounts {
    /// Files evaluated live.
    pub(crate) executed_live: BatchFileCount,
    /// Files satisfied directly from warm cache.
    pub(crate) replayed_cache: BatchFileCount,
    /// Total files rejected by the parser (`Live` + `Replayed`).
    pub(crate) rejected_total: BatchFileCount,
    /// Live-evaluated files rejected by the parser.
    pub(crate) rejected_live: BatchFileCount,
}

/// Per-file hits assembled in deterministic input order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchFileHits {
    /// Zero-based file index in the submitted batch.
    pub(crate) entry_index: BatchFileIndex,
    /// Repository-relative UTF-8 path for this file.
    pub(crate) entry_path: BatchFilePath,
    /// Emitted findings for this file.
    pub(crate) direct_hits: Vec<DirectHit>,
}

/// Per-file syntax rejection entry assembled in deterministic input order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchRejectedEntry {
    /// Zero-based file index in the submitted batch.
    pub(crate) rejected_index: BatchFileIndex,
    /// Repository-relative UTF-8 path.
    pub(crate) rejected_path: BatchFilePath,
    /// Syntax diagnostic byte spans recorded during rejection.
    pub(crate) rejected_spans: Vec<ByteSpan>,
}

/// Per-file diagnostic entry assembled in deterministic input order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchDiagnosticEntry {
    /// Zero-based file index in the submitted batch.
    pub(crate) diag_index: BatchFileIndex,
    /// Repository-relative UTF-8 path.
    pub(crate) diag_path: BatchFilePath,
    /// Collected diagnostic byte spans.
    pub(crate) diag_spans: Vec<ByteSpan>,
}

/// Complete report returned by `BatchServicePort::run_in_memory`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchInMemoryReport {
    /// Per-file findings in input order.
    pub(crate) file_hits: Vec<BatchFileHits>,
    /// Rejected files in input order.
    pub(crate) rejected: Vec<BatchRejectedEntry>,
    /// Collected diagnostics in input order.
    pub(crate) diagnostics: Vec<BatchDiagnosticEntry>,
    /// Sorted indices of files evaluated live.
    pub(crate) live_indices: Vec<BatchFileIndex>,
    /// Sorted indices of files replayed from warm cache.
    pub(crate) replayed_indices: Vec<BatchFileIndex>,
    /// Sorted indices of files reported as unreadable (`Flag::Lowered`).
    pub(crate) unreadable_indices: Vec<BatchFileIndex>,
    /// Batch execution counters.
    pub(crate) counts: BatchSingleCounts,
    /// Warm-cache open outcome.
    pub(crate) cache_status: CacheOpenStatus,
    /// Merged execution profile across workers.
    pub(crate) profile: WorkerProfileState,
}

/// Summary report returned by `BatchServicePort::run_stream`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchStreamReport {
    /// Sorted indices of files evaluated live.
    pub(crate) live_indices: Vec<BatchFileIndex>,
    /// Sorted indices of files replayed from warm cache.
    pub(crate) replayed_indices: Vec<BatchFileIndex>,
    /// Sorted indices of files reported as unreadable (`Flag::Lowered`).
    pub(crate) unreadable_indices: Vec<BatchFileIndex>,
    /// Batch execution counters.
    pub(crate) counts: BatchSingleCounts,
    /// Warm-cache open outcome.
    pub(crate) cache_status: CacheOpenStatus,
    /// Merged execution profile across workers.
    pub(crate) profile: WorkerProfileState,
}

/// Lightweight metadata for one additional corpus file exposed in the built-in `files` table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchCorpusEntry {
    /// Repository-relative UTF-8 file path.
    pub(crate) corpus_path: BatchFilePath,
    /// Logical line count.
    pub(crate) line_count: BatchLineCount,
    /// Exact source byte length.
    pub(crate) byte_len: BatchCorpusBytes,
}

/// Stage-2 policy when one or more Stage-1 files were syntax-rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BatchRejectedPolicy {
    /// Exclude rejected files from `files` and extracted relations before Stage 2.
    ExcludeFromComparison,
    /// Fail Stage 2 with `BatchError::IncompleteStageOne` if any Stage-1 file was rejected.
    FailComparison,
}

/// Completeness status of Stage-1 data seen by Stage-2 comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum BatchCompleteness {
    /// Every Stage-1 file was accepted.
    Complete,
    /// One or more Stage-1 syntax-rejected files were excluded from Stage 2.
    PartialExcludedRejected {
        /// Number of syntax-rejected files excluded.
        excluded_count: BatchFileCount,
    },
}

/// Input source for a unified multi-language and/or cross-file batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BatchUnifiedSource {
    /// Evaluate owned in-memory files and retain findings in memory.
    InMemory(Vec<BatchInMemoryEntry>),
    /// Load bounded source files lazily from disk under `root` (with optional overrides).
    Disk {
        /// Base directory joined with each relative path.
        root: PathBuf,
        /// Ordered disk and override items.
        entries: Vec<DiskWorkItem>,
    },
    /// Load files on demand via the streaming loader and deliver Stage-1 hits to the sink.
    Stream(Vec<BatchStreamEntry>),
}

/// Request executing a unified multi-language and/or cross-file batch.
#[derive(Clone, Debug)]
pub(crate) struct BatchMultiRequest {
    /// Per-language compiled Stage-1 match and extraction executables.
    pub(crate) languages: Box<[MultiLanguageSlot]>,
    /// Compiled Stage-2 comparison program.
    pub(crate) compare: EvalProgram,
    /// Mapping from compiled Stage-2 compare ordinal to caller pack ordinal.
    pub(crate) compare_rule_ordinals: Box<[BatchRuleOrdinal]>,
    /// Reserved built-in `files` relation and column identifiers.
    pub(crate) files_schema: BatchFilesSchemaNames,
    /// In-memory or streaming Stage-1 source files.
    pub(crate) source: BatchUnifiedSource,
    /// Additional corpus files exposed in built-in `files`.
    pub(crate) additional_files: Vec<BatchCorpusEntry>,
    /// Pre-parse screening strategy enforced during Stage-1 execution.
    pub(crate) screening: ScreeningStrategy,
    /// Profiling capture policy.
    pub(crate) capture: ProfileCapture,
    /// Stage-2 rejection policy.
    pub(crate) rejected_policy: BatchRejectedPolicy,
}

/// Complete report returned by `BatchServicePort::run_multi`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchMultiReport {
    /// Stage-1 findings in input order (empty when streamed).
    pub(crate) file_hits: Vec<BatchFileHits>,
    /// Stage-1 rejected files in input order.
    pub(crate) rejected: Vec<BatchRejectedEntry>,
    /// Collected Stage-1 diagnostics in input order.
    pub(crate) diagnostics: Vec<BatchDiagnosticEntry>,
    /// Deterministic sorted indices of files evaluated live.
    pub(crate) live_indices: Vec<BatchFileIndex>,
    /// Sorted indices of files reported as unreadable (`Flag::Lowered`).
    pub(crate) unreadable_indices: Vec<BatchFileIndex>,
    /// Stage-2 deterministically sorted and deduplicated hits.
    pub(crate) compare_hits: Vec<EvalHit>,
    /// Stage-1 completeness status seen by Stage 2.
    pub(crate) completeness: BatchCompleteness,
    /// Batch execution counters.
    pub(crate) counts: BatchSingleCounts,
    /// Merged Stage-1 execution profile.
    pub(crate) profile: WorkerProfileState,
}

/// Request opening a bounded-memory pull stream over a single-file or unified batch.
#[derive(Clone, Debug)]
pub(crate) enum BatchPullRequest {
    /// Single-file fast-path batch with warm-cache support.
    Single(Box<BatchInMemoryRequest>),
    /// Unified multi-language or cross-file batch.
    Multi(Box<BatchMultiRequest>),
}

/// Terminal summary emitted once after a pull stream finishes all windows and optional Stage 2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchPullSummary {
    /// Rejected files in input order.
    pub(crate) rejected: Vec<BatchRejectedEntry>,
    /// Collected diagnostics in input order.
    pub(crate) diagnostics: Vec<BatchDiagnosticEntry>,
    /// Sorted indices of files evaluated live.
    pub(crate) live_indices: Vec<BatchFileIndex>,
    /// Sorted indices of files replayed from warm cache.
    pub(crate) replayed_indices: Vec<BatchFileIndex>,
    /// Sorted indices of files reported as unreadable.
    pub(crate) unreadable_indices: Vec<BatchFileIndex>,
    /// Stage-1 completeness status seen by Stage 2.
    pub(crate) completeness: BatchCompleteness,
    /// Live/replayed/rejected file counters.
    pub(crate) counts: BatchSingleCounts,
    /// Warm-cache open outcome.
    pub(crate) cache_status: CacheOpenStatus,
    /// Merged execution profile.
    pub(crate) profile: WorkerProfileState,
}

/// One incremental item yielded by [`super::interface::BatchServicePort::open_pull_stream`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BatchPullItem {
    /// Finalized Stage-1 hits for one bounded execution window in exact publication order.
    Window(Vec<BatchFileHits>),
    /// Terminal Stage-2 hits (empty for single-file plans) and batch summary.
    Done {
        /// Finalized Stage-2 cross-file hits in deterministic order.
        compare_hits: Vec<EvalHit>,
        /// Terminal batch summary.
        summary: Box<BatchPullSummary>,
    },
}

/// Lightweight per-file metadata retained across pull-stream windows for Stage-2 `files` table synthesis.
pub(super) struct MultiFileMetaRow {
    /// Repository-relative UTF-8 path.
    pub(super) path: BatchFilePath,
    /// Logical line count.
    pub(super) line_count: BatchLineCount,
    /// Source byte length.
    pub(super) byte_len: BatchCorpusBytes,
    /// Parser acceptance verdict.
    pub(super) acceptance: SyntaxAcceptance,
}

/// Borrowed file path key used to detect duplicate file identities.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct BatchPathKey<'a>(pub(super) &'a str);

/// Owned relation name key used when merging extracted tables across languages.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ExtractedRelationKey(pub(super) Box<str>);

pub(super) struct CollectedSingleWorkers {
    pub(super) records: Vec<SingleWorkerRecord>,
    pub(super) profile: WorkerProfileState,
}

pub(super) struct CollectedMultiWorkers {
    pub(super) records: Vec<MultiWorkerRecord>,
    pub(super) profile: WorkerProfileState,
}

pub(super) enum MultiRecordHits {
    Collected(BatchFileHits),
    Streamed,
}

pub(super) enum CacheTokenSlot {
    Open(BatchToken),
    Closed,
}

pub(super) struct PreparedWork {
    pub(super) schedule: Vec<ScheduleEntry>,
    pub(super) source: SingleWorkSource,
}

#[derive(Clone, Copy)]
pub(super) enum BatchWindowLimit {
    Unbounded,
    Bounded,
}

pub(super) struct SingleOpenInput {
    pub(super) program: DirectProgram,
    pub(super) digest: BatchDigest,
    pub(super) domain: CacheDomainBounds,
    pub(super) source: BatchUnifiedSource,
    pub(super) screening: ScreeningStrategy,
    pub(super) capture: ProfileCapture,
}

impl From<BatchInMemoryRequest> for SingleOpenInput {
    fn from(r: BatchInMemoryRequest) -> Self {
        Self {
            program: r.in_mem_program,
            digest: r.in_mem_digest,
            domain: r.in_mem_domain,
            source: BatchUnifiedSource::from(r.in_mem_source),
            screening: r.in_mem_screening,
            capture: r.in_mem_capture,
        }
    }
}

impl From<BatchStreamRequest> for SingleOpenInput {
    fn from(r: BatchStreamRequest) -> Self {
        Self {
            program: r.stream_program,
            digest: r.stream_digest,
            domain: r.stream_domain,
            source: BatchUnifiedSource::Stream(r.stream_entries),
            screening: r.stream_screening,
            capture: r.stream_capture,
        }
    }
}

pub(super) struct SingleAccumData {
    pub(super) rejected: Vec<BatchRejectedEntry>,
    pub(super) diagnostics: Vec<BatchDiagnosticEntry>,
    pub(super) live_indices: Vec<BatchFileIndex>,
    pub(super) replayed_indices: Vec<BatchFileIndex>,
    pub(super) unreadable_indices: Vec<BatchFileIndex>,
    pub(super) rejected_live: BatchFileCount,
}

pub(super) struct MultiAccumData {
    pub(super) rejected: Vec<BatchRejectedEntry>,
    pub(super) diagnostics: Vec<BatchDiagnosticEntry>,
    pub(super) live_indices: Vec<BatchFileIndex>,
    pub(super) unreadable_indices: Vec<BatchFileIndex>,
    pub(super) rows_by_slot: Vec<Vec<ExtractedRow>>,
    pub(super) file_meta: Vec<MultiFileMetaRow>,
    pub(super) rejected_policy: BatchRejectedPolicy,
}

pub(super) struct SinglePullData {
    pub(super) batch: SingleWorkBatch,
    pub(super) schedule: VecDeque<ScheduleEntry>,
    pub(super) window: BatchWindowLimit,
    pub(super) acc: SingleAccumData,
    pub(super) profile: WorkerProfileState,
    pub(super) cache_status: CacheOpenStatus,
    pub(super) open_token: CacheTokenSlot,
}

pub(super) struct MultiPullData {
    pub(super) work: MultiWorkBatch,
    pub(super) schedule: VecDeque<ScheduleEntry>,
    pub(super) window: BatchWindowLimit,
    pub(super) acc: MultiAccumData,
    pub(super) profile: WorkerProfileState,
    pub(super) compare: EvalProgram,
    pub(super) compare_rule_ordinals: Box<[BatchRuleOrdinal]>,
    pub(super) files_schema: BatchFilesSchemaNames,
    pub(super) additional_files: Vec<BatchCorpusEntry>,
}

impl From<BatchInMemoryReport> for BatchStreamReport {
    fn from(d: BatchInMemoryReport) -> Self {
        Self {
            live_indices: d.live_indices,
            replayed_indices: d.replayed_indices,
            unreadable_indices: d.unreadable_indices,
            counts: d.counts,
            cache_status: d.cache_status,
            profile: d.profile,
        }
    }
}

impl From<ProfileCapture> for WorkerProfileState {
    fn from(capture: ProfileCapture) -> Self {
        match capture {
            ProfileCapture::Quiet => Self::Quiet,
            ProfileCapture::Detailed => Self::Detailed(Box::new(ExecutionProfile::empty())),
        }
    }
}

impl From<BatchCollectSource> for BatchUnifiedSource {
    fn from(source: BatchCollectSource) -> Self {
        match source {
            BatchCollectSource::InMemory(f) => Self::InMemory(f),
            BatchCollectSource::Disk { root, entries } => Self::Disk { root, entries },
        }
    }
}

/// Closed instrumentation point vocabulary for batch orchestration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BatchPoint {
    /// Run a single-file or streaming batch.
    RunSingle,
    /// Run a unified multi-language or cross-file batch.
    RunMulti,
    /// Warm-cache batch open status outcome point.
    WarmCacheLoad,
}

impl From<BatchPoint> for PointName {
    fn from(point: BatchPoint) -> Self {
        match point {
            BatchPoint::RunSingle => instrumentation::point_literal(BATCH_SINGLE_POINT.as_bytes()),
            BatchPoint::RunMulti => instrumentation::point_literal(BATCH_MULTI_POINT.as_bytes()),
            BatchPoint::WarmCacheLoad => {
                instrumentation::point_literal(WARM_CACHE_LOAD_POINT.as_bytes())
            }
        }
    }
}
