// tastemaker-ignore[idiomatic.arch/file-length]: Cohesive SDK passive data contract temporarily holding both typed BuiltQuery* specs and legacy RyoQL pack specs until the next PR deletes RyoQL.
//! SDK-owned passive data contracts for compilation, single-file, streaming, and multi-file runs.

use super::constants::SDK_RUN_POINT;
use instrumentation::PointName;
use ryo_engine::inbound::use_cases::query::types::{CompiledMultiPack, CompiledPack};
use ryo_language::{Flag, SyntaxAcceptance};
use ryo_operators::direct_match::schema::ProgramProfile;
use ryo_plan::query_builder::types::{MultiQuerySpec, QuerySpec};
use std::num::NonZeroUsize;
use std::path::PathBuf;

/// Named identifier for a bound language provider baked into derived cache fingerprints.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProviderName(pub String);

/// Caller-selected language provider registration descriptor.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProviderDescriptor {
    /// Human-readable provider identifier.
    pub name: ProviderName,
}

/// Ordered collection of caller-selected language providers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderRegistry {
    /// Registered provider descriptors in insertion order.
    pub providers: Vec<ProviderDescriptor>,
}

/// Logical module name referenced by `use <name>;` in RyoQL rules.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkModuleName(pub String);
/// Exact RyoQL fragment source body for a shared module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkModuleSource(pub String);
/// Named RyoQL fragment module supplied alongside SDK composition settings.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryModule {
    /// Logical module path imported by rules.
    pub module_name: SdkModuleName,
    /// Exact RyoQL fragment source text.
    pub module_source: SdkModuleSource,
}

/// Canonical rule identifier submitted for compilation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkRuleName(pub String);

/// Exact RyoQL rule source text submitted for compilation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkRuleSource(pub String);

/// One rule source compiled into a [`CompiledQuery`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleSource {
    /// Canonical rule identifier.
    pub rule_name: SdkRuleName,
    /// Exact RyoQL source text compiled for this rule.
    pub rule_source: SdkRuleSource,
}

/// Setting or parameter key name bound into a compiled pack descriptor.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkSettingKey(pub String);

/// Canonical serialized setting value bound into a compiled pack descriptor.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkSettingValue(pub String);

/// One key-value execution setting bound into a [`CompiledQuery`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuerySetting {
    /// Setting or parameter key name.
    pub setting_key: SdkSettingKey,
    /// Canonical serialized setting value.
    pub setting_value: SdkSettingValue,
}

/// SDK-owned Stage-1 rule pack specification compiled by `RunEntryServicePort::compile`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryPackSpec {
    /// Ordered rule sources lowered and compiled into the executable.
    pub pack_rules: Vec<RuleSource>,
    /// Ordered settings and parameters affecting execution semantics.
    pub pack_settings: Vec<QuerySetting>,
}

/// One typed Stage-1 [`QuerySpec`] compiled into a [`CompiledQuery`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BuiltQueryRule {
    /// Canonical rule identifier.
    pub rule_name: SdkRuleName,
    /// Typed Stage-1 query specification.
    pub query: QuerySpec,
}

/// SDK-owned Stage-1 pack specification compiled from typed [`QuerySpec`]s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BuiltQueryPackSpec {
    /// Ordered typed Stage-1 queries lowered, verified, and compiled into the executable.
    pub pack_rules: Vec<BuiltQueryRule>,
    /// Ordered settings and parameters affecting execution semantics.
    pub pack_settings: Vec<QuerySetting>,
}

/// Opaque 32-byte SHA-256 fingerprint derived internally from a compiled executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProgramFingerprintDigest(pub [u8; 32]);

/// Count of compiled rules in an SDK executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkRuleCount(pub usize);

/// Vocabulary syntax kind name indexed by `NodeKindCode`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkSyntaxKindName(pub Box<str>);

/// Pure passive compiled Stage-1 executable returned by `RunEntryServicePort::compile`.
#[derive(Clone, Debug)]
pub struct CompiledQuery {
    /// Underlying compiled Stage-1 workflow pack.
    pub(crate) compiled_pack: CompiledPack,
    /// Derived content-addressed fingerprint.
    pub compiled_fingerprint: ProgramFingerprintDigest,
    /// Number of compiled rules in this pack.
    pub compiled_rule_count: SdkRuleCount,
    /// Ordered vocabulary syntax kind names indexed by `NodeKindCode`.
    pub compiled_kind_names: Vec<SdkSyntaxKindName>,
    /// Static compilation profile summarizing clauses, screening, and dispatch fanout.
    pub compiled_profile: ProgramProfile,
}

/// Content-addressed warm cache storage configuration for batch query execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchCache {
    /// Execute without reading or writing cached per-file results.
    Off,
    /// Persist packed binary cache files inside this directory keyed by derived executable digest.
    Directory(PathBuf),
}

/// Worker concurrency strategy for batch query execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionWorkers {
    /// Evaluate files sequentially on the calling thread.
    Single,
    /// Evaluate files in parallel across `NonZeroUsize` threads with longest-first work-stealing.
    Parallel(NonZeroUsize),
}

/// Pre-parse screening policy for Stage-1 batch evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScreeningPolicy {
    /// Pre-parse screening gates may skip parsing files that cannot match.
    Screened,
    /// Always open syntax trees to collect full parser diagnostics.
    Diagnosed,
}

/// Passive composition settings supplied once to `ryo::factory::new`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SdkSettings {
    /// Canonical provider / dialect identity baked into derived cache fingerprints.
    pub provider_name: ProviderName,
    /// Worker concurrency strategy (`Single` or `Parallel(n)`).
    pub workers: ExecutionWorkers,
    /// Content-addressed warm cache storage configuration.
    pub cache: BatchCache,
    /// Pre-parse screening policy (`Screened` or `Diagnosed`).
    pub screening: ScreeningPolicy,
    /// Shared RyoQL fragment modules bound into the pattern library.
    pub modules: Vec<QueryModule>,
}

/// Zero-based index into the caller's batch file list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileIndex(pub usize);

/// Zero-based rule ordinal within a compiled rule pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleIndex(pub usize);

/// UTF-8 byte offset within a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteOffset(pub u32);

/// Compact kind discriminator of the matched syntax anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeKindCode(pub u16);

/// Repository-relative UTF-8 file path for a batch source entry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BatchPath(pub String);

/// Raw source bytes for one batch source entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchBytes(pub Vec<u8>);

/// Logical module path for host file context metadata.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkFileModule(pub Box<str>);

/// Exact or estimated byte count for a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkByteCount(pub u64);

/// Elapsed per-file execution duration in nanoseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkDurationNanos(pub u64);

/// Count of AST nodes visited or files seen in a batch or delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkNodeCount(pub usize);

/// Count of anchor dispatches observed in a batch or delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkDispatchCount(pub usize);

/// Count of structural or emitted hits observed in a batch or delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkHitCount(pub usize);

/// Count of files accounted in batch or multi-file statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkFileCount(pub usize);

/// Count of Stage-1 summary rows extracted across accepted files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkExtractedRows(pub usize);

/// Count of Stage-1 or Stage-2 clauses compiled or executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkClauseCount(pub usize);

/// Logical line count of an additional corpus file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkLineCount(pub u64);

/// Exact corpus byte length of an additional corpus file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkCorpusBytes(pub usize);

/// One owned source file submitted for batch structural evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// Repository-relative UTF-8 file path.
    pub path: BatchPath,
    /// Raw file source bytes.
    pub source: BatchBytes,
}

/// UTF-8 byte range of one collected parser or semantic diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DiagnosticSpan {
    /// Inclusive UTF-8 start byte offset.
    pub span_start: ByteOffset,
    /// Exclusive UTF-8 end byte offset.
    pub span_end: ByteOffset,
}

/// Execution stage that emitted a file diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagnosticStage {
    /// Stage-1 parsing, matching, and summary extraction.
    StageOne,
}

/// Diagnostics collected for one file tagged with its batch index, path, and stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiagnostic {
    /// Zero-based index of the file in the batch request.
    pub diag_file_index: FileIndex,
    /// Repository-relative UTF-8 path of the file.
    pub diag_path: BatchPath,
    /// Execution stage that emitted these diagnostics.
    pub diag_stage: DiagnosticStage,
    /// Parser or semantic diagnostic spans recorded for this file.
    pub diag_spans: Vec<DiagnosticSpan>,
}

/// Stable syntax anchor identity for one emitted structural finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HitIdentity {
    /// Inclusive anchor start byte offset.
    pub anchor_start: ByteOffset,
    /// Exclusive anchor end byte offset.
    pub anchor_end: ByteOffset,
    /// Syntax kind code of the anchor.
    pub anchor_kind: NodeKindCode,
}

/// One deduplicated structural finding emitted for a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MatchHit {
    /// Zero-based rule ordinal that emitted this hit.
    pub rule: RuleIndex,
    /// Anchor identity within the file.
    pub id: HitIdentity,
    /// Inclusive emitted span start byte offset.
    pub start: ByteOffset,
    /// Exclusive emitted span end byte offset.
    pub end: ByteOffset,
}

/// Borrowed bounded slice of finalized hits delivered via `QuerySinkServicePort::on_file_chunk`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SdkHitChunk<'a>(pub &'a [MatchHit]);

/// Deduplicated structural hits emitted for one file in a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFindings {
    /// Zero-based index of the file in the batch request.
    pub file_index: FileIndex,
    /// Structural findings emitted for this file.
    pub hits: Vec<MatchHit>,
}

/// One source file rejected by the language parser alongside its collected syntax diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RejectedFile {
    /// Zero-based index of the rejected file in the batch request.
    pub rejected_file_index: FileIndex,
    /// Repository-relative UTF-8 path of the rejected file.
    pub rejected_path: BatchPath,
    /// Parser syntax diagnostic byte spans recorded during rejection.
    pub rejected_diagnostics: Vec<DiagnosticSpan>,
}

/// Explicit live-execution, cache-replay, and rejection counters for a batch query run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchStats {
    /// Files evaluated live by the execution engine.
    pub files_executed: SdkFileCount,
    /// Files replayed directly from the packed warm cache.
    pub files_from_cache: SdkFileCount,
    /// Total files rejected by the language parser (live + replayed).
    pub files_rejected: SdkFileCount,
    /// Live-evaluated files rejected by the language parser.
    pub files_rejected_live: SdkFileCount,
}

/// Whether batch execution records granular execution profile counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileRecording {
    /// Execute without per-stage profiling counters.
    Off,
    /// Record granular execution counters across the batch.
    On,
}

/// SDK-owned summary of recorded execution counters across a batch run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileSummary {
    /// Total files seen by live or cached execution.
    pub files_seen: SdkFileCount,
    /// Files screened out before parsing.
    pub files_screened_out: SdkFileCount,
    /// Files parsed into syntax trees.
    pub files_parsed: SdkFileCount,
    /// Total syntax nodes visited.
    pub nodes_visited: SdkNodeCount,
    /// Total clause anchor dispatches.
    pub anchor_dispatches: SdkDispatchCount,
    /// Total structural candidate hits.
    pub structural_hits: SdkHitCount,
    /// Total emitted deduplicated findings.
    pub emitted_hits: SdkHitCount,
}

/// Profile output produced by an SDK batch query run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordedProfile {
    /// Profiling counters were not requested.
    Off,
    /// Aggregated execution counters recorded during batch evaluation.
    Recorded(ProfileSummary),
}

/// Result of initializing the warm cache for a batch run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheLoadOutcome {
    /// Warm caching was disabled for this batch.
    Disabled,
    /// Warm caching was enabled and initialized a new cache file (cold run).
    Created,
    /// Warm caching loaded and verified an existing `.ryocache` file from disk.
    Loaded,
}

/// Whether a delivered file outcome was evaluated live or replayed from warm cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheDisposition {
    /// File was evaluated live by the execution engine.
    Live,
    /// File was satisfied directly from the packed warm cache.
    Replayed,
}

/// SDK batch execution request over ordered repository source files.
#[derive(Clone, Debug)]
pub struct RunRequest {
    /// Compiled Stage-1 executable produced by `RunEntryServicePort::compile`.
    pub program: CompiledQuery,
    /// Ordered repository files to evaluate.
    pub files: Vec<SourceFile>,
    /// Whether to record granular execution counters.
    pub recording: ProfileRecording,
}

/// SDK batch execution report carrying findings, rejections, diagnostics, cache accounting, and profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunReport {
    /// Per-file findings in deterministic input order.
    pub files: Vec<FileFindings>,
    /// Files rejected by the language parser in deterministic input order.
    pub rejected_files: Vec<RejectedFile>,
    /// Collected diagnostics tagged by file and stage in deterministic input order.
    pub diagnostics: Vec<FileDiagnostic>,
    /// Deterministic sorted indices of files evaluated live in this batch.
    pub live_file_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files replayed directly from warm cache.
    pub replayed_file_indices: Vec<FileIndex>,
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stats: BatchStats,
    /// Whether the warm cache was disabled, newly created, or loaded from disk.
    pub cache_load: CacheLoadOutcome,
    /// Optional aggregated execution profile.
    pub profile: RecordedProfile,
}

/// Per-file filesystem and logical context metadata passed into `FileContext` and warm-cache keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileContextMeta {
    /// Whether the file carries executable permission bits.
    pub executable: Flag,
    /// Whether the file was readable on disk.
    pub readable: Flag,
    /// Logical module path when applicable.
    pub module: SdkFileModule,
}

/// Loaded raw bytes and file-context metadata returned by a caller's `FileLoaderServicePort`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedSourceFile {
    /// Raw file source bytes loaded on demand under the engine's in-flight byte budget.
    pub loaded_source: BatchBytes,
    /// File context metadata (`executable`, `readable`, `module`).
    pub loaded_meta: FileContextMeta,
}

/// Lightweight file descriptor submitted to [`StreamRunRequest`] prior to on-demand loading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamFileEntry {
    /// Repository-relative UTF-8 file path.
    pub stream_path: BatchPath,
    /// Estimated byte length used for LPT work scheduling and in-flight byte budgeting.
    pub estimated_bytes: SdkByteCount,
}

/// Per-file outcome delivered immediately to `QuerySinkServicePort` on completion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDelivery {
    /// Zero-based index of the file in the batch request.
    pub delivery_index: FileIndex,
    /// Repository-relative UTF-8 file path.
    pub delivery_path: BatchPath,
    /// Independent syntax acceptance verdict (`Accepted` vs `Rejected`).
    pub acceptance: SyntaxAcceptance,
    /// Deduplicated structural or lexical hits emitted for this file.
    pub delivery_hits: Vec<MatchHit>,
    /// Collected syntax or semantic diagnostic spans for this file.
    pub delivery_diagnostics: Vec<DiagnosticSpan>,
    /// Whether this file was executed live or replayed from warm cache.
    pub cache_disposition: CacheDisposition,
    /// Exact source byte length observed for this file.
    pub source_bytes: SdkByteCount,
    /// Per-file wall time in nanoseconds when profiling is enabled.
    pub wall_ns: SdkDurationNanos,
    /// Per-file visited AST node delta when profiling is enabled.
    pub delivery_nodes: SdkNodeCount,
    /// Per-file anchor dispatch delta when profiling is enabled.
    pub delivery_dispatches: SdkDispatchCount,
    /// Per-file structural hit delta when profiling is enabled.
    pub delivery_structural_hits: SdkHitCount,
}

/// SDK streaming batch request evaluated with lazy per-file loading and immediate sink delivery.
#[derive(Clone, Debug)]
pub struct StreamRunRequest {
    /// Compiled Stage-1 executable produced by `RunEntryServicePort::compile`.
    pub stream_program: CompiledQuery,
    /// Ordered repository file descriptors loaded on demand by the caller's loader.
    pub stream_files: Vec<StreamFileEntry>,
    /// Whether to record granular execution counters.
    pub stream_recording: ProfileRecording,
}

/// Summary report emitted after streaming every per-file outcome through `QuerySinkServicePort`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamRunReport {
    /// Deterministic sorted indices of files evaluated live in this batch.
    pub stream_live_indices: Vec<FileIndex>,
    /// Deterministic sorted indices of files replayed directly from warm cache.
    pub stream_replayed_indices: Vec<FileIndex>,
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stream_stats: BatchStats,
    /// Whether the warm cache was disabled, newly created, or loaded from disk.
    pub stream_cache_load: CacheLoadOutcome,
    /// Optional aggregated execution profile represented as an explicit state.
    pub stream_profile: RecordedProfile,
}

/// Hosted relation name validated prior to Stage-2 comparison.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkRelationName(pub String);

/// Hosted column name validated prior to Stage-2 comparison.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkColumnName(pub String);

/// UTF-8 scalar text value inside a hosted cell or static query parameter.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkCellText(pub String);

/// Signed 64-bit scalar integer value inside a hosted cell or static query parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkCellNumber(pub i64);

/// Named parameter key supplied to a parameterized multi-file RyoQL rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SdkParamName(pub String);

/// Cell value type declared in a [`HostedColumnSpec`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostedCellType {
    /// UTF-8 string value.
    Text,
    /// Signed 64-bit integer value.
    Number,
    /// Repository-relative logical file path.
    File,
    /// File-qualified byte span.
    Span,
}

/// Whether a hosted relation column permits [`HostedCell::Absent`] values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostedColumnNullability {
    /// Every row must provide a non-absent cell of the declared [`HostedCellType`].
    NonNull,
    /// Rows may supply [`HostedCell::Absent`] in addition to the declared [`HostedCellType`].
    Nullable,
}

/// One column declaration inside a [`HostedRelationSpec`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostedColumnSpec {
    /// Column name.
    pub col_name: SdkColumnName,
    /// Declared value type for this column.
    pub cell_type: HostedCellType,
    /// Whether [`HostedCell::Absent`] is permitted in this column.
    pub nullability: HostedColumnNullability,
}

/// Declaration of one caller-hosted relation referenced during multi-file query compilation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostedRelationSpec {
    /// Relation name (must not be blank or the reserved built-in `files`).
    pub rel_name: SdkRelationName,
    /// Ordered column specifications.
    pub rel_columns: Vec<HostedColumnSpec>,
}

/// One typed cell stored in a [`HostedTable`] row or emitted in a [`CompareFinding`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostedCell {
    /// Missing / undefined scalar value.
    Absent,
    /// UTF-8 string value.
    Text(SdkCellText),
    /// Signed 64-bit integer value.
    Number(SdkCellNumber),
    /// Repository-relative logical file path.
    File(BatchPath),
    /// File-qualified byte span.
    Span {
        /// Repository-relative logical file path.
        span_file: BatchPath,
        /// Inclusive UTF-8 start byte offset.
        span_start: ByteOffset,
        /// Exclusive UTF-8 end byte offset.
        span_end: ByteOffset,
    },
}

/// One typed row inside a [`HostedTable`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostedRow {
    /// Positional cells aligned with [`HostedTable::table_columns`].
    pub cells: Vec<HostedCell>,
}

/// Caller-supplied relation table visible to Stage-2 `compare` clauses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostedTable {
    /// Relation name (must not be blank or the reserved built-in `files`).
    pub table_name: SdkRelationName,
    /// Ordered column names.
    pub table_columns: Vec<SdkColumnName>,
    /// Rows belonging to this hosted relation.
    pub table_rows: Vec<HostedRow>,
}

/// Static parameter value supplied when compiling a parameterized multi-file RyoQL rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryParamValue {
    /// Scalar UTF-8 string parameter.
    Text(SdkCellText),
    /// Scalar signed 64-bit integer parameter.
    Number(SdkCellNumber),
    /// Ordered list of UTF-8 string parameters.
    TextList(Vec<SdkCellText>),
    /// Ordered list of signed 64-bit integer parameters.
    NumberList(Vec<SdkCellNumber>),
}

/// One named parameter binding supplied to [`MultiFileRuleSpec`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryParamBinding {
    /// Parameter name without leading sigil.
    pub param_name: SdkParamName,
    /// Typed parameter value.
    pub param_value: QueryParamValue,
}

/// One rule inside a fused multi-rule 2-stage [`MultiFilePackSpec`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFileRuleSpec {
    /// Canonical rule identifier.
    pub multi_rule_name: SdkRuleName,
    /// Exact RyoQL source text (`match`, `extract`, and/or `compare` clauses).
    pub multi_rule_source: SdkRuleSource,
    /// Static parameter bindings substituted before lowering this rule.
    pub multi_rule_params: Vec<QueryParamBinding>,
}

/// Fused multi-rule 2-stage pack specification compiled by `RunEntryServicePort::compile_multi`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFilePackSpec {
    /// Ordered rules lowered and compiled into one fused Stage-1 + Stage-2 executable.
    pub multi_rules: Vec<MultiFileRuleSpec>,
    /// Specifications of any caller-hosted tables referenced by Stage-2 `compare` clauses.
    pub hosted_specs: Vec<HostedRelationSpec>,
}

/// One typed 2-stage [`MultiQuerySpec`] inside a [`BuiltMultiQueryPackSpec`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BuiltMultiQueryRule {
    /// Canonical rule identifier.
    pub multi_rule_name: SdkRuleName,
    /// Typed 2-stage multi-file query specification.
    pub multi_query: MultiQuerySpec,
}

/// Fused multi-rule 2-stage pack specification compiled from typed [`MultiQuerySpec`]s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BuiltMultiQueryPackSpec {
    /// Ordered typed 2-stage queries lowered, verified, and compiled into one fused executable.
    pub multi_rules: Vec<BuiltMultiQueryRule>,
    /// Specifications of any caller-hosted tables referenced by Stage-2 `compare` clauses.
    pub hosted_specs: Vec<HostedRelationSpec>,
}

/// Pure passive compiled 2-stage executable returned by `RunEntryServicePort::compile_multi`.
#[derive(Clone, Debug)]
pub struct CompiledMultiFileQuery {
    /// Underlying compiled 2-stage workflow pack.
    pub(crate) multi_pack: CompiledMultiPack,
    /// Derived SHA-256 fingerprint covering all stages and schemas.
    pub multi_fingerprint: ProgramFingerprintDigest,
    /// Number of Stage-1 extraction clauses compiled.
    pub extract_clauses: SdkClauseCount,
}

/// Metadata for an additional corpus file exposed in the built-in `files` table without Stage-1 parsing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorpusFileMeta {
    /// Repository-relative UTF-8 path of the file.
    pub corpus_path: BatchPath,
    /// Logical line count using the canonical Stage-1 line-start definition.
    pub corpus_lines: SdkLineCount,
    /// Exact source byte length.
    pub corpus_bytes: SdkCorpusBytes,
}

/// Explicit Stage-2 comparison policy when one or more Stage-1 files were syntax-rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RejectedFilePolicy {
    /// Exclude syntax-rejected files from `files` and hosted tables before Stage-2 comparison.
    ExcludeFromComparison,
    /// Fail Stage-2 comparison with `IncompleteStageOne` if any input file was syntax-rejected.
    FailComparison,
}

/// Explicit completeness status of Stage-1 inputs supplied to Stage-2 comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComparisonCompleteness {
    /// Every input file was accepted in Stage 1.
    Complete,
    /// One or more syntax-rejected files were excluded from `files` and extracted relations.
    PartialExcludedRejected {
        /// Number of syntax-rejected files excluded from Stage-2 comparison inputs.
        excluded_files: SdkFileCount,
    },
}

/// Optional byte span attached to a [`CompareFinding`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CompareHitSpan {
    /// Finding applies to the entire file without a byte range.
    FileOnly,
    /// Finding targets a specific byte range within [`CompareFinding::compare_file`].
    Range {
        /// Inclusive UTF-8 start byte offset.
        range_start: ByteOffset,
        /// Exclusive UTF-8 end byte offset.
        range_end: ByteOffset,
    },
}

/// One named structured payload cell emitted on a [`CompareFinding`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompareCellEntry {
    /// Column key emitted by the compare rule.
    pub cell_column: SdkColumnName,
    /// Typed cell value.
    pub cell_value: HostedCell,
}

/// One deterministically ordered cross-file finding emitted by Stage-2 comparison.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CompareFinding {
    /// Zero-based rule ordinal inside the compiled program.
    pub compare_rule: RuleIndex,
    /// Repository-relative logical file path.
    pub compare_file: BatchPath,
    /// Optional byte span within `compare_file`.
    pub compare_span: CompareHitSpan,
    /// Deterministic structured key-value payload cells emitted by the rule.
    pub compare_cells: Vec<CompareCellEntry>,
}

/// Honest accounting counters for 2-stage multi-file execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultiFileStats {
    /// Files evaluated by Stage-1 rule matching.
    pub multi_executed: SdkFileCount,
    /// Files evaluated by Stage-1 row extraction.
    pub multi_extracted: SdkFileCount,
    /// Files rejected by the language parser.
    pub multi_rejected: SdkFileCount,
    /// Total Stage-1 summary rows extracted across accepted files.
    pub rows_extracted: SdkExtractedRows,
    /// Number of Stage-2 comparison clauses evaluated.
    pub compare_clauses_executed: SdkClauseCount,
}

/// SDK multi-file execution request carrying compiled pack, source files, corpus files, and hosted tables.
#[derive(Clone, Debug)]
pub struct MultiFileRunRequest {
    /// Compiled 2-stage executable produced by `RunEntryServicePort::compile_multi`.
    pub multi_program: CompiledMultiFileQuery,
    /// Ordered repository source files to evaluate in Stage 1.
    pub multi_files: Vec<SourceFile>,
    /// Additional corpus files exposed in the built-in `files` table without Stage-1 parsing.
    pub additional_files: Vec<CorpusFileMeta>,
    /// Caller-supplied hosted relation tables visible to Stage-2 `compare` clauses.
    pub hosted_tables: Vec<HostedTable>,
    /// Whether to record granular Stage-1 execution counters.
    pub multi_recording: ProfileRecording,
    /// Policy governing Stage-2 comparison when any Stage-1 file is syntax-rejected.
    pub rejected_policy: RejectedFilePolicy,
}

/// SDK multi-file execution report carrying Stage-1 findings, rejections, diagnostics, completeness, and Stage-2 hits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFileRunReport {
    /// Stage-1 single-file findings in deterministic input order.
    pub multi_findings: Vec<FileFindings>,
    /// Stage-1 parser-rejected files in deterministic input order.
    pub multi_rejected_files: Vec<RejectedFile>,
    /// Diagnostics collected per file and execution stage in deterministic input order.
    pub multi_diagnostics: Vec<FileDiagnostic>,
    /// Stage-2 deterministically sorted and deduplicated cross-file findings.
    pub compare_hits: Vec<CompareFinding>,
    /// Explicit completeness status of Stage-1 data supplied to Stage-2 comparison.
    pub completeness: ComparisonCompleteness,
    /// Honest accounting of Stage-1 matching, extraction, rejections, and Stage-2 clauses.
    pub multi_stats: MultiFileStats,
    /// Optional aggregated Stage-1 execution profile.
    pub multi_profile: RecordedProfile,
}

/// Measurement point vocabulary emitted by `RunEntryService`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SdkRunPoint {
    /// Measured execution of `RunEntryServicePort::run`.
    Run,
}
impl From<SdkRunPoint> for PointName {
    fn from(point: SdkRunPoint) -> Self {
        match point {
            SdkRunPoint::Run => const { instrumentation::point_literal(SDK_RUN_POINT) },
        }
    }
}
