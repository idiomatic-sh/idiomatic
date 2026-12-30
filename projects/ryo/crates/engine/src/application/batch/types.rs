//! Plain data types exchanged across `BatchServicePort` and scheduled batch workers.

use super::constants::{
    BATCH_MULTI_POINT, BATCH_SINGLE_POINT, CACHE_OUTCOME_CREATED, CACHE_OUTCOME_DISABLED,
    CACHE_OUTCOME_LOADED, WARM_CACHE_LOAD_POINT,
};
use super::errors::BatchError;
use crate::outbound::cache::types::{BatchToken, CacheDomainBounds, CacheOpenStatus};
use instrumentation::{OutcomeName, PointName};
use ryo_language::{ByteSpan, Flag, SyntaxAcceptance};
use ryo_operators::compare::schema::{
    CompareHit, CompareProgram, ExtractProgram, ExtractedRow, RelationSet,
};
use ryo_operators::direct_match::schema::{DirectHit, DirectProgram, ExecutionProfile};
use ryo_plan::compare_plan::types::CompareCellType;

/// Raw 32-byte pack fingerprint supplied to batch execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchDigest(pub(crate) [u8; 32]);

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

/// Logical line count of an additional corpus file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchLineCount(pub(crate) u64);

/// Exact source byte length of an additional corpus file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchCorpusBytes(pub(crate) usize);

/// Count of summary rows extracted across accepted files in Stage 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchExtractedRows(pub(crate) usize);

/// Count of compiled Stage-2 comparison clauses executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchClauseCount(pub(crate) usize);

/// Caller-assigned pack rule ordinal used to remap Stage-1 and Stage-2 hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchRuleOrdinal(pub(crate) usize);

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

/// One in-memory source entry stored inside a scheduled batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchInMemoryEntry {
    /// Repository-relative UTF-8 path.
    pub(crate) entry_path: BatchFilePath,
    /// Raw source bytes.
    pub(crate) entry_bytes: BatchFileBytes,
}

/// Input source list and delivery route for a scheduled single-file batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SingleWorkSource {
    /// Evaluate owned in-memory files and collect all findings in worker summaries.
    InMemory(Vec<BatchInMemoryEntry>),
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

/// Per-file payload retained inside `SingleWorkerRecord` (omitted when streamed directly to sink).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RetainedSinglePayload {
    /// Findings and diagnostics were already delivered to the streaming sink.
    Streamed,
    /// Findings and diagnostics retained in memory for `QueryReport` assembly.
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

/// Shared batch payload passed through `SchedulerOutboundPort<MultiWorkBatch>`.
#[derive(Clone, Debug)]
pub(crate) struct MultiWorkBatch {
    /// Whether an ordinary Stage-1 match program is active (`Flag::Raised`) or compare-only (`Flag::Lowered`).
    pub(crate) has_match_program: Flag,
    /// Active Stage-1 match program (`empty_program` when compare-only).
    pub(crate) match_program: DirectProgram,
    /// Whether Stage-1 summary extraction has at least one compiled clause.
    pub(crate) has_extract: Flag,
    /// Compiled Stage-1 summary extraction program.
    pub(crate) extract: ExtractProgram,
    /// In-memory source entries evaluated in Stage 1.
    pub(crate) multi_entries: Vec<BatchInMemoryEntry>,
    /// Profiling capture policy.
    pub(crate) multi_capture: ProfileCapture,
}

/// Summary record produced by a worker for one completed Stage-1 multi-file entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MultiWorkerRecord {
    /// Zero-based file index in the batch.
    pub(crate) index: BatchFileIndex,
    /// Repository-relative UTF-8 path.
    pub(crate) path: BatchFilePath,
    /// Honest syntax acceptance verdict.
    pub(crate) acceptance: SyntaxAcceptance,
    /// Stage-1 ordinary findings emitted for this file.
    pub(crate) hits: Vec<DirectHit>,
    /// Collected syntax/semantic diagnostics for this file.
    pub(crate) diagnostics: Vec<ByteSpan>,
    /// Stage-1 summary rows extracted for this file (cleared when rejected).
    pub(crate) extracted_rows: Vec<ExtractedRow>,
}

/// Final output returned by one multi-file Stage-1 worker thread.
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

/// Nullability policy for one expected caller-hosted relation column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum BatchHostedNullability {
    /// Column forbids `CompareCell::Absent`.
    NonNull,
    /// Column permits `CompareCell::Absent`.
    Nullable,
}

/// Expected hosted relation name validated before Stage 2.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchHostedRelationName(pub(crate) Box<str>);

/// Expected hosted column name validated before Stage 2.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BatchHostedColumnName(pub(crate) Box<str>);

/// Built-in `files` relation and column identifiers supplied by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchFilesSchemaNames {
    /// Reserved built-in relation name (`files`).
    pub(crate) files_relation: BatchHostedRelationName,
    /// Path column name (`path`).
    pub(crate) files_path_col: BatchHostedColumnName,
    /// Line count column name (`lines`).
    pub(crate) files_lines_col: BatchHostedColumnName,
    /// Byte length column name (`bytes`).
    pub(crate) files_bytes_col: BatchHostedColumnName,
}

/// Expected column definition for one caller-hosted relation.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct BatchExpectedColumn {
    /// Required column name at this positional index.
    pub(crate) col_name: BatchHostedColumnName,
    /// Required logical cell type.
    pub(crate) col_type: CompareCellType,
    /// Required nullability contract.
    pub(crate) col_nullability: BatchHostedNullability,
}

/// Expected schema of one caller-hosted relation validated prior to Stage 2.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct BatchExpectedHosted {
    /// Required relation name.
    pub(crate) rel_name: BatchHostedRelationName,
    /// Required ordered column definitions.
    pub(crate) rel_columns: Box<[BatchExpectedColumn]>,
}

/// Request executing an in-memory Stage-1 batch.
#[derive(Clone, Debug)]
pub(crate) struct BatchInMemoryRequest {
    /// Compiled Stage-1 direct-match program.
    pub(crate) in_mem_program: DirectProgram,
    /// Derived pack fingerprint before screening partition.
    pub(crate) in_mem_digest: BatchDigest,
    /// Validated hit-identity domain for warm cache verification.
    pub(crate) in_mem_domain: CacheDomainBounds,
    /// Ordered in-memory files to evaluate.
    pub(crate) in_mem_entries: Vec<BatchInMemoryEntry>,
    /// Profiling capture policy.
    pub(crate) in_mem_capture: ProfileCapture,
    /// Pre-parse screening strategy.
    pub(crate) in_mem_screening: ScreeningStrategy,
}

/// One file entry submitted to a streaming Stage-1 batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchStreamEntry {
    /// Repository-relative UTF-8 path.
    pub(crate) stream_path: BatchFilePath,
    /// Estimated source byte length for LPT scheduling and byte budgeting.
    pub(crate) estimated_len: BatchByteCount,
}

/// Request executing a streaming Stage-1 batch.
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

/// Explicit accounting counters for a single-file or streaming batch.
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
    /// Exclude rejected files from `files` and hosted tables before Stage 2.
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

/// Explicit accounting counters for a 2-stage multi-file batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BatchMultiCounts {
    /// Files evaluated by Stage-1 matching.
    pub(crate) executed_files: BatchFileCount,
    /// Files evaluated by Stage-1 extraction.
    pub(crate) extracted_files: BatchFileCount,
    /// Files rejected by the parser.
    pub(crate) rejected_files: BatchFileCount,
    /// Total Stage-1 summary rows extracted across accepted files.
    pub(crate) extracted_rows: BatchExtractedRows,
    /// Number of Stage-2 comparison clauses evaluated.
    pub(crate) compare_clauses: BatchClauseCount,
}

/// Request executing a 2-stage multi-file batch.
#[derive(Clone, Debug)]
pub(crate) struct BatchMultiRequest {
    /// Whether an ordinary Stage-1 match program is active.
    pub(crate) has_match_program: Flag,
    /// Active Stage-1 match program (`empty_program` when compare-only).
    pub(crate) match_program: DirectProgram,
    /// Mapping from compiled Stage-1 match ordinal to caller pack ordinal.
    pub(crate) match_rule_ordinals: Box<[BatchRuleOrdinal]>,
    /// Compiled Stage-1 extraction program.
    pub(crate) extract: ExtractProgram,
    /// Compiled Stage-2 comparison program.
    pub(crate) compare: CompareProgram,
    /// Mapping from compiled Stage-2 compare ordinal to caller pack ordinal.
    pub(crate) compare_rule_ordinals: Box<[BatchRuleOrdinal]>,
    /// Expected caller-hosted relation schemas validated prior to Stage 2.
    pub(crate) expected_hosted: Vec<BatchExpectedHosted>,
    /// Reserved built-in `files` relation and column identifiers.
    pub(crate) files_schema: BatchFilesSchemaNames,
    /// In-memory Stage-1 source files.
    pub(crate) entries: Vec<BatchInMemoryEntry>,
    /// Additional corpus files exposed in built-in `files`.
    pub(crate) additional_files: Vec<BatchCorpusEntry>,
    /// Caller-supplied hosted tables visible to Stage 2.
    pub(crate) hosted_tables: Vec<RelationSet>,
    /// Profiling capture policy.
    pub(crate) capture: ProfileCapture,
    /// Stage-2 rejection policy.
    pub(crate) rejected_policy: BatchRejectedPolicy,
}

/// Complete report returned by `BatchServicePort::run_multi`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BatchMultiReport {
    /// Stage-1 findings in input order.
    pub(crate) file_hits: Vec<BatchFileHits>,
    /// Stage-1 rejected files in input order.
    pub(crate) rejected: Vec<BatchRejectedEntry>,
    /// Collected Stage-1 diagnostics in input order.
    pub(crate) diagnostics: Vec<BatchDiagnosticEntry>,
    /// Stage-2 deterministically sorted and deduplicated hits.
    pub(crate) compare_hits: Vec<CompareHit>,
    /// Stage-1 completeness status seen by Stage 2.
    pub(crate) completeness: BatchCompleteness,
    /// Multi-file execution counters.
    pub(crate) counts: BatchMultiCounts,
    /// Merged Stage-1 execution profile.
    pub(crate) profile: WorkerProfileState,
}

/// Closed instrumentation point vocabulary for batch orchestration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BatchPoint {
    /// Run a single-file or streaming batch.
    RunSingle,
    /// Run a 2-stage multi-file batch.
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

/// Closed instrumentation outcome vocabulary for warm-cache batch initialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CacheOutcomeLabel {
    /// Warm cache disabled.
    Disabled,
    /// Cold run creating a new cache file.
    Created,
    /// Warm run loading an existing cache file.
    Loaded,
}

impl From<CacheOpenStatus> for CacheOutcomeLabel {
    fn from(status: CacheOpenStatus) -> Self {
        match status {
            CacheOpenStatus::Disabled => Self::Disabled,
            CacheOpenStatus::Created => Self::Created,
            CacheOpenStatus::Loaded => Self::Loaded,
        }
    }
}

impl From<CacheOutcomeLabel> for OutcomeName {
    fn from(label: CacheOutcomeLabel) -> Self {
        match label {
            CacheOutcomeLabel::Disabled => OutcomeName::from(CACHE_OUTCOME_DISABLED),
            CacheOutcomeLabel::Created => OutcomeName::from(CACHE_OUTCOME_CREATED),
            CacheOutcomeLabel::Loaded => OutcomeName::from(CACHE_OUTCOME_LOADED),
        }
    }
}
