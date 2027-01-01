//! Public request, language registration, compiled pack, streaming delivery, and report data contracts.

use super::constants::{
    COUNT_FILES_EXECUTED, COUNT_FILES_FROM_CACHE, COUNT_FILES_REJECTED, COUNT_ROWS_IN,
    COUNT_ROWS_OUT, QUERY_COMPILE_POINT, QUERY_RUN_POINT,
};
use crate::application::batch::types::MultiLanguageSlot;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::{ByteSpan, Flag, ProviderCapabilities, SyntaxAcceptance};
use ryo_operators::compare::schema::{EvalHit, EvalProgram};
use ryo_operators::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionProfile, FileContext, FileExecutionOutcome, ProgramProfile,
};
use ryo_operators::direct_match::types::DirectExtractPlan;
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_plan::query_builder::schema::MultiQuerySpec;
use ryo_relations::description::types::LanguageName;
use std::num::NonZeroUsize;
use std::path::PathBuf;

/// Domain-separated SHA-256 fingerprint derived internally from a compiled executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProgramFingerprint(pub [u8; 32]);

/// Sealed SHA-256 digest binding a compiled pack to its originating language contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ProviderContractDigest(pub(crate) [u8; 32]);

/// Zero-based index into the engine's registered languages list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LanguageIndex(pub usize);

/// Pure passive static metadata exported by one registered language provider for pack compilation.
#[derive(Clone, Debug)]
pub struct LanguageSpec {
    /// Canonical language name (`provider_identity()` prefix before `:`).
    pub name: LanguageName,
    /// Authoritative provider behavioral identity hashed into cache fingerprints.
    pub provider_identity: ProviderIdentity,
    /// Live syntax-tree vocabulary of the provider.
    pub vocab: WalkVocabulary,
    /// Compile-time capability contract of the provider.
    pub capabilities: ProviderCapabilities,
}

/// Count of compiled rules enforced during warm-cache validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackRuleCount(pub usize);

/// Count of vocabulary syntax kinds enforced during warm-cache validation (`0` when unbounded).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KindCount(pub usize);

/// Validated hit-identity domain enforced when decoding or inserting warm-cache outcomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CacheIdentityDomain {
    /// Number of compiled rules (`DirectHit::rule.0 < rule_count.0`).
    pub rule_count: PackRuleCount,
    /// Number of vocabulary syntax kinds (`DirectHit::id.kind < kind_count.0`, or `0` when unbounded).
    pub kind_count: KindCount,
}

/// Setting key name baked into a compiled pack descriptor.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SettingKeyName(pub Box<str>);

/// Canonical setting value text baked into a compiled pack descriptor.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SettingValueText(pub Box<str>);

/// One configuration key-value setting bound into a compiled pack.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DescriptorSetting {
    /// Setting or parameter key name.
    pub key: SettingKeyName,
    /// Canonical serialized setting value.
    pub value: SettingValueText,
}

/// Content-addressed warm cache storage configuration for batch query execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchCache {
    /// Execute without reading or writing cached per-file results.
    Off,
    /// Persist one packed binary cache file per [`ProgramFingerprint`] inside this directory.
    Directory(PathBuf),
}

/// Pre-parse screening policy for Stage-1 execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreeningPolicy {
    /// Pre-parse screening gates may skip parsing files that cannot match.
    Screened,
    /// Always open syntax trees to collect full parser diagnostics.
    Diagnosed,
}

/// Worker concurrency strategy for batch query execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExecutionWorkers {
    /// Evaluate files sequentially on the calling thread.
    Single,
    /// Evaluate files in parallel across `NonZeroUsize` threads with longest-first work-stealing.
    Parallel(NonZeroUsize),
}

/// Composition settings supplied once to `ryo_engine::factory::new`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeSettings {
    /// Worker concurrency strategy (`Single` or `Parallel(n)`).
    pub workers: ExecutionWorkers,
    /// Content-addressed warm cache storage configuration.
    pub cache: BatchCache,
    /// Pre-parse screening policy (`Screened` or `Diagnosed`).
    pub screening: ScreeningPolicy,
}

/// Result of initializing the warm cache for a batch run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheLoadOutcome {
    /// Warm caching was disabled for this batch.
    Disabled,
    /// Warm caching was enabled and no prior `.ryocache` file existed on disk (cold run).
    Created,
    /// Warm caching loaded and verified an existing `.ryocache` file from disk.
    Loaded,
}

/// Whether one delivered file outcome was computed live or replayed from warm cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheDisposition {
    /// File was evaluated live by the execution engine.
    Live,
    /// File was satisfied directly from the packed warm cache.
    Replayed,
}

/// Zero-based index into the caller's batch file list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileIndex(pub usize);

/// Caller-assigned pack rule ordinal mapped onto compiled Stage-1 and Stage-2 findings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackRuleOrdinal(pub usize);

/// Repository-relative UTF-8 file path for a batch source entry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BatchPath(pub String);

/// Raw source bytes for one batch source entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchBytes(pub Vec<u8>);

/// Logical module path assigned to one file in host context metadata.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileModulePath(pub Box<str>);

/// Canonical rule name submitted for compilation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleName(pub Box<str>);

/// Vocabulary syntax kind name indexed by `KindBits`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SyntaxKindName(pub Box<str>);

/// Borrowed bounded slice of finalized hits delivered via `QuerySinkServicePort::on_file_chunk`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileHitChunk<'a>(pub &'a [DirectHit]);

/// Byte length or estimated byte weight of a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteLength(pub u64);

/// Logical line count of a corpus source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CorpusLineCount(pub u64);

/// Exact corpus file byte length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CorpusByteCount(pub usize);

/// Per-file elapsed duration in nanoseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DurationNanos(pub u64);

/// Per-file visited AST node delta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VisitedNodeCount(pub usize);

/// Per-file anchor dispatch delta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AnchorDispatchCount(pub usize);

/// Per-file structural hit delta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StructuralHitCount(pub usize);

/// Count of files accounted in batch execution statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileCount(pub usize);

/// Count of Stage-1 extraction or Stage-2 comparison clauses compiled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClauseCount(pub usize);

/// One owned source file submitted for batch structural evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// Repository-relative UTF-8 file path.
    pub path: BatchPath,
    /// Raw file source bytes.
    pub source: BatchBytes,
    /// Host file metadata (`executable`, `readable`, `module`).
    pub meta: FileContextMeta,
}

/// One on-disk file entry submitted to [`BatchFiles::Disk`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DiskFileEntry {
    /// Repository-relative UTF-8 file path.
    pub path: BatchPath,
    /// Optional logical module path (empty when absent).
    pub module: FileModulePath,
}

/// Per-file filesystem and logical context metadata passed into `FileContext` and warm-cache keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileContextMeta {
    /// Whether the file carries executable permission bits.
    pub executable: Flag,
    /// Whether the file was readable on disk.
    pub readable: Flag,
    /// Logical module path when applicable.
    pub module: FileModulePath,
}

/// Loaded raw bytes and file-context metadata returned by `FileLoaderServicePort`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedSourceFile {
    /// Raw file source bytes loaded on demand under `InFlightByteBudget`.
    pub source: BatchBytes,
    /// File context metadata (`executable`, `readable`, `module`).
    pub meta: FileContextMeta,
}

/// Lightweight entry describing one file in a streaming batch prior to on-demand loading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamFileEntry {
    /// Repository-relative UTF-8 file path.
    pub path: BatchPath,
    /// Estimated byte length used for LPT work scheduling and in-flight byte budgeting.
    pub estimated_bytes: ByteLength,
}

/// Lightweight metadata for an additional corpus file exposed in the built-in `files` table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorpusFileMeta {
    /// Repository-relative UTF-8 path of the file.
    pub path: BatchPath,
    /// Logical line count using the canonical Stage-1 `FileLines` line-start definition.
    pub lines: CorpusLineCount,
    /// Exact source byte length.
    pub bytes: CorpusByteCount,
}

/// Per-file outcome delivered immediately to `QuerySinkServicePort` on completion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDelivery {
    /// Zero-based index of the file in the batch request.
    pub file_index: FileIndex,
    /// Repository-relative UTF-8 file path.
    pub path: BatchPath,
    /// Independent syntax acceptance verdict (`Accepted` vs `Rejected`).
    pub acceptance: SyntaxAcceptance,
    /// Deduplicated structural or lexical hits emitted for this file.
    pub hits: Vec<DirectHit>,
    /// Collected syntax or semantic diagnostic spans for this file.
    pub diagnostics: Vec<ByteSpan>,
    /// Whether this file was executed live or replayed from warm cache.
    pub cache_disposition: CacheDisposition,
    /// Exact source byte length observed for this file.
    pub source_bytes: ByteLength,
    /// Per-file wall time in nanoseconds (0 when disabled).
    pub wall_ns: DurationNanos,
    /// Per-file visited AST node delta when profiling is enabled.
    pub nodes_visited: VisitedNodeCount,
    /// Per-file anchor dispatch delta when profiling is enabled.
    pub anchor_dispatches: AnchorDispatchCount,
    /// Per-file structural hit delta when profiling is enabled.
    pub structural_hits: StructuralHitCount,
}

/// Deduplicated structural hits emitted for one file in a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFindings {
    /// Zero-based index of the file in the batch request.
    pub file_index: FileIndex,
    /// Repository-relative UTF-8 path of the file.
    pub path: BatchPath,
    /// Structural findings emitted for this file.
    pub hits: Vec<DirectHit>,
}

/// Execution stage that produced one file's collected diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagnosticStage {
    /// Stage-1 parsing, structural matching, and summary extraction.
    StageOne,
}

/// Diagnostics collected for one source file tagged by file index, path, and execution stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiagnostic {
    /// Zero-based index of the file in the batch request.
    pub file_index: FileIndex,
    /// Repository-relative UTF-8 path of the file.
    pub path: BatchPath,
    /// Execution stage that emitted these diagnostics.
    pub stage: DiagnosticStage,
    /// Parser or semantic diagnostic spans within the file.
    pub spans: Vec<ByteSpan>,
}

/// One source file rejected by the language parser alongside its collected syntax diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RejectedFile {
    /// Zero-based index of the rejected file in the batch request.
    pub file_index: FileIndex,
    /// Repository-relative UTF-8 path of the rejected file.
    pub path: BatchPath,
    /// Parser syntax diagnostic byte spans recorded during rejection.
    pub diagnostics: Vec<ByteSpan>,
}

/// Explicit execution, cache-replay, and rejection counters for a batch query run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchExecutionStats {
    /// Files evaluated live by the execution engine.
    pub files_executed: FileCount,
    /// Files satisfied directly from the packed warm cache.
    pub files_from_cache: FileCount,
    /// Total files rejected by the language parser (`Live` + `Replayed`).
    pub files_rejected: FileCount,
    /// Live-evaluated files rejected by the language parser.
    pub files_rejected_live: FileCount,
}

/// Explicit Stage-2 comparison policy when one or more Stage-1 files were syntax-rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RejectedFilePolicy {
    /// Exclude syntax-rejected files from `files` and extracted relations before Stage-2 comparison.
    ExcludeFromComparison,
    /// Fail Stage-2 comparison with `IncompleteStageOne` if any Stage-1 file was rejected.
    FailComparison,
}

/// Explicit completeness status of Stage-1 data supplied to Stage-2 comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComparisonCompleteness {
    /// Every input file was accepted in Stage 1.
    Complete,
    /// One or more syntax-rejected files were excluded from Stage-2 comparison tables.
    PartialExcludedRejected {
        /// Number of syntax-rejected files excluded.
        excluded_files: FileCount,
    },
}

/// Whether batch execution records granular `ExecutionProfile` counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfileRecording {
    /// Execute without per-stage profiling counters.
    Off,
    /// Record granular query execution counters across the batch.
    On,
}

/// Aggregated Stage-1 execution profile counters emitted when profiling is enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchExecutionProfile {
    /// Total files seen by live or cached execution.
    pub files_seen: FileCount,
    /// Files screened out before parsing.
    pub files_screened_out: FileCount,
    /// Files parsed into live syntax trees.
    pub files_parsed: FileCount,
    /// Total syntax nodes visited.
    pub nodes_visited: VisitedNodeCount,
    /// Total clause anchor dispatches.
    pub anchor_dispatches: AnchorDispatchCount,
    /// Total structural candidate hits.
    pub structural_hits: StructuralHitCount,
    /// Total emitted deduplicated findings.
    pub emitted_hits: StructuralHitCount,
    /// Total walk time in nanoseconds.
    pub total_walk_ns: DurationNanos,
}

/// Profile output produced by a batch query run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordedProfile {
    /// Profiling counters were not requested.
    Off,
    /// Aggregated query execution counters recorded during batch evaluation.
    Recorded(BatchExecutionProfile),
}

/// One rule name and typed unified [`MultiQuerySpec`] compiled into a pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltRuleEntry {
    /// Canonical rule identifier.
    pub name: RuleName,
    /// Typed unified single-file or cross-file query specification.
    pub spec: MultiQuerySpec,
}

/// Request compiling a unified rule pack from typed [`MultiQuerySpec`]s or pre-lowered [`MatchPlan`]s.
#[derive(Clone, Debug)]
pub enum CompilePackRequest {
    /// Lower, verify, and compile ordered typed unified [`MultiQuerySpec`]s and settings.
    FromBuilt {
        /// Ordered typed query specifications.
        rules: Vec<BuiltRuleEntry>,
        /// Ordered execution settings affecting cache identity.
        settings: Vec<DescriptorSetting>,
    },
    /// Physically compile pre-lowered Stage-1 [`MatchPlan`]s on language 0.
    FromPlans {
        /// Ordered rule names matching `plans`.
        rule_names: Vec<RuleName>,
        /// Ordered execution settings affecting cache identity.
        settings: Vec<DescriptorSetting>,
        /// Pre-lowered match plans.
        plans: Vec<MatchPlan>,
    },
}

/// Closed physical execution plan sealed inside [`CompiledPack`].
#[derive(Clone, Debug)]
pub(crate) enum CompiledExecutionPlan {
    /// Pure single-file, single-language pack running on the zero-overhead warm-cached lane.
    SingleFile {
        /// Physically compiled Stage-1 direct-match program.
        program: Box<DirectProgram>,
    },
    /// Unified multi-language and/or cross-file (extract + compare) pack.
    Unified {
        /// Per-language compiled Stage-1 match and extraction slots.
        languages: Box<[MultiLanguageSlot]>,
        /// Physically compiled Stage-2 hash-indexed comparison program.
        compare: EvalProgram,
        /// Mapping from compiled Stage-2 compare rule ordinal to caller pack rule ordinal.
        compare_rule_ordinals: Box<[PackRuleOrdinal]>,
    },
}

/// Per-file screening and profiling execution plan dispatched into [`super::interface::LanguageWorkersServicePort`].
#[derive(Debug)]
pub enum LanguageEvalPlan<'a> {
    /// Screened evaluation without profiling counters.
    Screened,
    /// Diagnosed evaluation without profiling counters.
    Diagnosed,
    /// Screened evaluation accumulating into `ExecutionProfile`.
    ScreenedProfiled(&'a mut ExecutionProfile),
    /// Diagnosed evaluation accumulating into `ExecutionProfile`.
    DiagnosedProfiled(&'a mut ExecutionProfile),
}

/// Per-file evaluation request dispatched into [`super::interface::LanguageWorkersServicePort`].
#[derive(Debug)]
pub struct LanguageEvalInput<'a> {
    /// Target registered language slot index.
    pub lang: LanguageIndex,
    /// Compiled Stage-1 direct-match program for `lang`.
    pub program: &'a DirectProgram,
    /// Optional Stage-1 extraction sink bound for this file.
    pub extract: DirectExtractPlan<'a>,
    /// File path and host metadata.
    pub file: FileContext<'a>,
    /// Raw file bytes.
    pub source: ByteSlice<'a>,
    /// Screening and profiling dispatch plan.
    pub plan: LanguageEvalPlan<'a>,
}

/// Per-file evaluation outcome returned by [`super::interface::LanguageWorkersServicePort`].
#[derive(Debug)]
pub struct LanguageEvalOutput(pub FileExecutionOutcome);

/// Ordered static metadata list for all registered language providers.
#[derive(Clone, Debug)]
pub struct LanguageSpecs(pub Vec<LanguageSpec>);

/// Pure passive compiled unified executable returned by `QueryUseCase::compile`.
///
/// The execution plan and provider contract digest are sealed `pub(crate)` so external callers
/// cannot construct or swap a pack's executable plan:
/// ```compile_fail
/// use ryo_engine::inbound::use_cases::query::types::{CacheIdentityDomain, ClauseCount, CompiledPack, KindCount, PackRuleCount};
/// fn forge(other: CompiledPack) -> CompiledPack {
///     CompiledPack {
///         fingerprint: other.fingerprint,
///         domain: CacheIdentityDomain { rule_count: PackRuleCount(0_usize), kind_count: KindCount(0_usize) },
///         profile: other.profile,
///         kind_names: other.kind_names,
///         extract_clauses: ClauseCount(0_usize),
///         compare_clauses: ClauseCount(0_usize),
///     }
/// }
/// ```
#[derive(Clone, Debug)]
pub struct CompiledPack {
    /// Sealed physical execution plan (`SingleFile` fast path vs `Unified`).
    pub(crate) execution: CompiledExecutionPlan,
    /// Internally derived content-addressed fingerprint.
    pub fingerprint: ProgramFingerprint,
    /// Sealed provider contract digest verified before execution or warm-cache access.
    pub(crate) provider_contract: ProviderContractDigest,
    /// Validated hit-identity domain enforced on warm-cache decode and insertion.
    pub domain: CacheIdentityDomain,
    /// Static Stage-1 compilation profile summary.
    pub profile: ProgramProfile,
    /// Ordered vocabulary syntax kind names indexed by `KindBits` (primary language).
    pub kind_names: Box<[SyntaxKindName]>,
    /// Number of Stage-1 extraction clauses compiled across all languages.
    pub extract_clauses: ClauseCount,
    /// Number of Stage-2 comparison clauses compiled.
    pub compare_clauses: ClauseCount,
}

/// Source-file input source for a [`BatchRequest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchFiles {
    /// Owned in-memory files evaluated with zero disk I/O.
    Memory(Vec<SourceFile>),
    /// On-disk files loaded lazily on demand under `root` inside the bounded-RAM budget.
    Disk {
        /// Base directory joined with each relative path.
        root: PathBuf,
        /// Ordered repository-relative disk entries with optional logical module paths.
        files: Vec<DiskFileEntry>,
        /// In-memory overrides replacing or supplementing disk entries for incremental evaluation.
        overrides: Vec<SourceFile>,
    },
}

/// Batch evaluation request supplied to `QueryUseCase::query`.
#[derive(Clone, Debug)]
pub struct BatchRequest {
    /// Compiled unified pack executed against `files`.
    pub program: CompiledPack,
    /// Ordered repository files (in-memory or lazily loaded from disk).
    pub files: BatchFiles,
    /// Additional corpus files exposed in the built-in `files` relation.
    pub additional_files: Vec<CorpusFileMeta>,
    /// Whether to record granular execution counters.
    pub recording: ProfileRecording,
    /// Policy governing Stage-2 comparison when any Stage-1 file is syntax-rejected.
    pub rejected_policy: RejectedFilePolicy,
}

/// Streaming batch evaluation request supplied to `QueryUseCase::query_stream`.
#[derive(Clone, Debug)]
pub struct StreamQueryRequest {
    /// Compiled unified pack executed against `entries`.
    pub stream_program: CompiledPack,
    /// Ordered file entries loaded lazily by the injected `FileLoaderServicePort`.
    pub entries: Vec<StreamFileEntry>,
    /// Additional corpus files exposed in the built-in `files` relation.
    pub additional_files: Vec<CorpusFileMeta>,
    /// Whether to record granular execution counters.
    pub stream_recording: ProfileRecording,
    /// Policy governing Stage-2 comparison when any Stage-1 file is syntax-rejected.
    pub rejected_policy: RejectedFilePolicy,
}

/// Complete batch evaluation output emitted by `QueryUseCase::query`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchReport {
    /// Per-file findings in deterministic input order.
    pub files: Vec<FileFindings>,
    /// Files rejected by the language parser in deterministic input order.
    pub rejected_files: Vec<RejectedFile>,
    /// Collected diagnostics tagged by file and execution stage in deterministic order.
    pub diagnostics: Vec<FileDiagnostic>,
    /// Deterministic sorted indices of files evaluated live in this batch.
    pub live_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files replayed directly from warm cache.
    pub replayed_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files reported as unreadable (`Flag::Lowered`).
    pub unreadable_file_indices: Vec<FileIndex>,
    /// Cross-file and payload-bearing findings emitted by Stage-2 comparison.
    pub compare_hits: Vec<EvalHit>,
    /// Completeness status of Stage-1 inputs seen by Stage-2 comparison.
    pub completeness: ComparisonCompleteness,
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stats: BatchExecutionStats,
    /// Whether the warm cache was disabled, newly created, or loaded from disk.
    pub cache_load: CacheLoadOutcome,
    /// Optional aggregated execution profile represented as an explicit state.
    pub profile: RecordedProfile,
}

/// Summary report emitted after streaming every per-file outcome through `QuerySinkServicePort`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamQueryReport {
    /// Deterministic sorted indices of files evaluated live in this batch.
    pub live_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files replayed directly from warm cache.
    pub replayed_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files reported as unreadable (`Flag::Lowered`).
    pub unreadable_file_indices: Vec<FileIndex>,
    /// Cross-file and payload-bearing findings emitted by Stage-2 comparison.
    pub compare_hits: Vec<EvalHit>,
    /// Completeness status of Stage-1 inputs seen by Stage-2 comparison.
    pub completeness: ComparisonCompleteness,
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stats: BatchExecutionStats,
    /// Whether the warm cache was disabled, newly created, or loaded from disk.
    pub cache_load: CacheLoadOutcome,
    /// Optional aggregated execution profile represented as an explicit state.
    pub profile: RecordedProfile,
}

/// Final summary emitted once when [`super::interface::QueryUseCase::open_stream`] finishes all files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullStreamSummary {
    /// Files rejected by the language parser in deterministic input order.
    pub rejected_files: Vec<RejectedFile>,
    /// Collected diagnostics tagged by file and execution stage in deterministic order.
    pub diagnostics: Vec<FileDiagnostic>,
    /// Deterministic sorted indices of files evaluated live in this batch.
    pub live_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files replayed directly from warm cache.
    pub replayed_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files reported as unreadable (`Flag::Lowered`).
    pub unreadable_file_indices: Vec<FileIndex>,
    /// Completeness status of Stage-1 inputs seen by Stage-2 comparison.
    pub completeness: ComparisonCompleteness,
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stats: BatchExecutionStats,
    /// Whether the warm cache was disabled, newly created, or loaded from disk.
    pub cache_load: CacheLoadOutcome,
    /// Optional aggregated execution profile represented as an explicit state.
    pub profile: RecordedProfile,
}

/// One incremental item yielded by [`super::interface::QueryUseCase::open_stream`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamStep {
    /// Finalized Stage-1 findings for one bounded execution window in exact publication order.
    Window(Vec<FileFindings>),
    /// Terminal Stage-2 hits and batch summary emitted once after all windows complete.
    Done {
        /// Finalized Stage-2 cross-file hits in deterministic order.
        compare_hits: Vec<EvalHit>,
        /// Terminal batch summary.
        summary: Box<PullStreamSummary>,
    },
}

/// Batch-only transport service for workflows executing `compile` and `query` without streaming ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchTransportService;

/// Active streaming transport pairing a caller-supplied loader and sink for `QueryUseCase::query_stream`.
#[derive(Clone, Copy, Debug)]
pub struct StreamTransportService<L, S> {
    /// On-demand per-file loader invoked inside the engine's in-flight byte budget.
    pub loader: L,
    /// Thread-safe per-file streaming findings sink.
    pub sink: S,
}

/// Request dispatched to [`super::interface::StreamTransportServicePort::dispatch`].
#[derive(Debug)]
pub enum StreamTransportAction<'a> {
    /// Load source bytes and metadata for one streamed file entry.
    LoadFile {
        /// Zero-based file ordinal.
        index: FileIndex,
        /// Repository-relative path of the file to load.
        path: &'a BatchPath,
    },
    /// Deliver one bounded mid-file chunk of finalized hits.
    DeliverChunk {
        /// Zero-based file ordinal.
        file_index: FileIndex,
        /// Slice of finalized hits in this chunk.
        hits: FileHitChunk<'a>,
    },
    /// Deliver one completed file's acceptance, tail hits, diagnostics, and counters.
    DeliverFile(FileDelivery),
}

/// Reply returned by [`super::interface::StreamTransportServicePort::dispatch`].
#[derive(Debug)]
pub enum StreamTransportReply {
    /// Source file loaded for `StreamTransportAction::LoadFile`.
    Loaded(LoadedSourceFile),
    /// Delivery acknowledged for `DeliverChunk` or `DeliverFile`.
    Delivered,
}

/// Borrowed repository-relative path key used for deduplication inside `merge_disk_entries`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct DiskPathKey<'a>(pub(super) &'a str);

/// Explicit active-vs-closed state for a pull-stream `query.run` instrumentation span.
pub(super) enum StreamSpanState<S> {
    /// Span has been entered and awaits `leave`.
    Active(S),
    /// Span has already been closed.
    Closed,
}

/// RAII measurement guard closing a pull-stream `query.run` span on completion, error, or early drop.
pub(super) struct StreamRunGuard<'a, I: Instruments> {
    /// Borrowed instrumentation sink.
    pub(super) instruments: &'a I,
    /// Active start token or closed marker.
    pub(super) span: StreamSpanState<I::Start>,
    /// Input file count recorded on leave.
    pub(super) rows_in: FileCount,
    /// Output findings count accumulated across windows and Stage 2.
    pub(super) rows_out: FileCount,
    /// Batch execution stats recorded on completion.
    pub(super) stats: BatchExecutionStats,
}

impl<I: Instruments> Drop for StreamRunGuard<'_, I> {
    fn drop(&mut self) {
        if let StreamSpanState::Active(start) =
            std::mem::replace(&mut self.span, StreamSpanState::Closed)
        {
            let to_amount = |value: FileCount| match u64::try_from(value.0) {
                Ok(v) => CountAmount::from(v),
                Err(_) => CountAmount::from(u64::MAX),
            };
            let counts = [
                (CountName::from(COUNT_ROWS_IN), self.rows_in),
                (CountName::from(COUNT_ROWS_OUT), self.rows_out),
                (
                    CountName::from(COUNT_FILES_EXECUTED),
                    self.stats.files_executed,
                ),
                (
                    CountName::from(COUNT_FILES_FROM_CACHE),
                    self.stats.files_from_cache,
                ),
                (
                    CountName::from(COUNT_FILES_REJECTED),
                    self.stats.files_rejected,
                ),
            ]
            .map(|(name, value)| MeasurementCount {
                name,
                value: to_amount(value),
            });
            self.instruments.leave(start, &counts);
        }
    }
}

/// Closed instrumentation point vocabulary for batch query execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueryPoint {
    /// Compile a unified query pack.
    Compile,
    /// Run a batch or streaming query.
    Run,
}

impl From<QueryPoint> for PointName {
    fn from(point: QueryPoint) -> Self {
        match point {
            QueryPoint::Compile => instrumentation::point_literal(QUERY_COMPILE_POINT.as_bytes()),
            QueryPoint::Run => instrumentation::point_literal(QUERY_RUN_POINT.as_bytes()),
        }
    }
}
