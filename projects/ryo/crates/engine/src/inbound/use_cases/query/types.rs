//! Public request, compiled pack, streaming delivery, multi-file, and report data contracts.

use super::constants::{QUERY_COMPILE_POINT, QUERY_MULTI_POINT, QUERY_RUN_POINT};
use instrumentation::PointName;
use ryo_language::{ByteSpan, Flag, SyntaxAcceptance};
use ryo_operators::compare::schema::{CompareHit, CompareProgram, ExtractProgram, RelationSet};
use ryo_operators::direct_match::schema::{DirectHit, DirectProgram};
use ryo_plan::compare_plan::types::{
    CompareCellType, ComparePlan, ExtractPlan, ParameterBindings, QueryPlan,
};
use ryo_plan::pattern_plan::types::MatchPlan;
use ryo_plan::query_builder::types::{MultiQuerySpec, QuerySpec};
use std::num::NonZeroUsize;
use std::path::PathBuf;

/// Domain-separated SHA-256 fingerprint derived internally from a compiled executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProgramFingerprint(pub [u8; 32]);

/// Sealed SHA-256 digest binding a compiled pack to its originating provider contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ProviderContractDigest(pub(crate) [u8; 32]);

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

/// Logical adapter or dialect name baked into derived cache fingerprints.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AdapterIdentifier(pub String);

/// Shared RyoQL fragment module name referenced by `use <name>;`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModuleName(pub String);

/// Shared RyoQL fragment module source body.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModuleSourceText(pub String);

/// Shared RyoQL fragment module supplied at workflow composition.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryModuleSource {
    /// Canonical module identifier referenced by `use <name>;` in rules.
    pub name: ModuleName,
    /// RyoQL fragment definitions exported by this module.
    pub source: ModuleSourceText,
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
pub struct QuerySettings {
    /// Logical adapter identifier baked into derived cache fingerprints.
    pub adapter_id: AdapterIdentifier,
    /// Worker concurrency strategy (`Single` or `Parallel(n)`).
    pub workers: ExecutionWorkers,
    /// Content-addressed warm cache storage configuration.
    pub cache: BatchCache,
    /// Pre-parse screening policy (`Screened` or `Diagnosed`).
    pub screening: ScreeningPolicy,
    /// Shared RyoQL fragment modules bound into the pattern library.
    pub modules: Vec<QueryModuleSource>,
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

/// RyoQL rule source text submitted for compilation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuleSourceText(pub Box<str>);

/// Vocabulary syntax kind name indexed by `KindBits`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SyntaxKindName(pub Box<str>);

/// Hosted relation column name validated prior to Stage-2 comparison.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostedColumnName(pub Box<str>);

/// Hosted relation name validated prior to Stage-2 comparison.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostedRelationName(pub Box<str>);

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

/// Count of summary rows extracted during Stage 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExtractedRowCount(pub usize);

/// Count of Stage-1 or Stage-2 clauses compiled or executed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClauseCount(pub usize);

/// One owned source file submitted for batch structural evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// Repository-relative UTF-8 file path.
    pub path: BatchPath,
    /// Raw file source bytes.
    pub source: BatchBytes,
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

/// Whether batch execution records granular `ExecutionProfile` counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfileRecording {
    /// Execute without per-stage profiling counters.
    Off,
    /// Record granular RyoQL execution counters across the batch.
    On,
}

/// Aggregated Stage-1 execution profile counters emitted when profiling is enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueryExecutionProfile {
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
    /// Aggregated RyoQL execution counters recorded during batch evaluation.
    Recorded(QueryExecutionProfile),
}

/// One rule name and RyoQL source string compiled into a Stage-1 pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleSourceEntry {
    /// Canonical rule identifier.
    pub name: RuleName,
    /// RyoQL rule source text.
    pub source: RuleSourceText,
}

/// One rule name and typed Stage-1 [`QuerySpec`] compiled into a Stage-1 pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltRuleEntry {
    /// Canonical rule identifier.
    pub name: RuleName,
    /// Typed Stage-1 query specification.
    pub spec: QuerySpec,
}

/// Request compiling a Stage-1 rule pack from RyoQL sources, typed [`QuerySpec`]s, or pre-lowered [`MatchPlan`]s.
#[derive(Clone, Debug)]
pub enum CompilePackRequest {
    /// Lower and compile ordered RyoQL rule sources and settings.
    FromSources {
        /// Ordered rule sources.
        rules: Vec<RuleSourceEntry>,
        /// Ordered execution settings affecting cache identity.
        settings: Vec<DescriptorSetting>,
    },
    /// Lower, verify, and compile ordered typed [`QuerySpec`]s and settings.
    FromBuilt {
        /// Ordered typed query specifications.
        rules: Vec<BuiltRuleEntry>,
        /// Ordered execution settings affecting cache identity.
        settings: Vec<DescriptorSetting>,
    },
    /// Physically compile pre-lowered Stage-1 [`MatchPlan`]s.
    FromPlans {
        /// Ordered rule names matching `plans`.
        rule_names: Vec<RuleName>,
        /// Ordered execution settings affecting cache identity.
        settings: Vec<DescriptorSetting>,
        /// Pre-lowered match plans.
        plans: Vec<MatchPlan>,
    },
}

/// Pure passive compiled Stage-1 executable returned by `QueryUseCase::compile`.
///
/// Every execution-authoritative field is sealed `pub(crate)` so external callers cannot forge
/// or mutate a legitimate pack's program, fingerprint, domain, or kind table:
/// ```compile_fail
/// use ryo_engine::inbound::use_cases::query::types::{CacheIdentityDomain, CompiledPack, KindCount, PackRuleCount, ProgramFingerprint};
/// fn forge(program: ryo_operators::direct_match::schema::DirectProgram) -> CompiledPack {
///     CompiledPack { program, fingerprint: ProgramFingerprint([0_u8; 32]), domain: CacheIdentityDomain { rule_count: PackRuleCount(0_usize), kind_count: KindCount(0_usize) }, kind_names: Box::new([]) }
/// }
/// ```
/// ```compile_fail
/// use ryo_engine::inbound::use_cases::query::types::CompiledPack;
/// fn swap(mut a: CompiledPack, b: &CompiledPack) { a.program = b.program().clone(); }
/// ```
/// ```compile_fail
/// use ryo_engine::inbound::use_cases::query::types::CompiledPack;
/// fn swap(mut a: CompiledPack, b: &CompiledPack) { a.fingerprint = b.fingerprint(); }
/// ```
/// ```compile_fail
/// use ryo_engine::inbound::use_cases::query::types::CompiledPack;
/// fn swap(mut a: CompiledPack, b: &CompiledPack) { a.domain = b.domain(); }
/// ```
/// ```compile_fail
/// use ryo_engine::inbound::use_cases::query::types::CompiledPack;
/// fn swap(mut a: CompiledPack, b: &CompiledPack) { a.kind_names = b.kind_names().into(); }
/// ```
#[derive(Clone, Debug)]
pub struct CompiledPack {
    /// Physically compiled Stage-1 direct-match program.
    pub(crate) program: DirectProgram,
    /// Internally derived content-addressed fingerprint.
    pub(crate) fingerprint: ProgramFingerprint,
    /// Sealed provider contract digest verified before execution or warm-cache access.
    pub(crate) provider_contract: ProviderContractDigest,
    /// Validated hit-identity domain enforced on warm-cache decode and insertion.
    pub(crate) domain: CacheIdentityDomain,
    /// Ordered vocabulary syntax kind names indexed by `KindBits`.
    pub(crate) kind_names: Box<[SyntaxKindName]>,
}

/// Batch evaluation request supplied to `QueryUseCase::query`.
#[derive(Clone, Debug)]
pub struct QueryRequest {
    /// Compiled Stage-1 pack executed against `files`.
    pub program: CompiledPack,
    /// Ordered repository files to evaluate.
    pub files: Vec<SourceFile>,
    /// Whether to record granular execution counters.
    pub recording: ProfileRecording,
}

/// Streaming batch evaluation request supplied to `QueryUseCase::query_stream`.
#[derive(Clone, Debug)]
pub struct StreamQueryRequest {
    /// Compiled Stage-1 pack executed against `entries`.
    pub stream_program: CompiledPack,
    /// Ordered file entries loaded lazily by the injected `FileLoaderServicePort`.
    pub entries: Vec<StreamFileEntry>,
    /// Whether to record granular execution counters.
    pub stream_recording: ProfileRecording,
}

/// Complete batch evaluation output emitted by `QueryUseCase::query`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryReport {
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
    /// Honest accounting of live executions, cache replays, and parser rejections.
    pub stats: BatchExecutionStats,
    /// Whether the warm cache was disabled, newly created, or loaded from disk.
    pub cache_load: CacheLoadOutcome,
    /// Optional aggregated execution profile represented as an explicit state.
    pub profile: RecordedProfile,
}

/// Whether a hosted relation column permits `CompareCell::Absent` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ColumnNullability {
    /// Every row must provide a non-absent cell matching the declared `CompareCellType`.
    NonNull,
    /// Rows may supply `CompareCell::Absent` in addition to the declared `CompareCellType`.
    Nullable,
}

/// One expected column definition inside an [`ExpectedHostedSchema`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExpectedHostedColumn {
    /// Exact required column name at this positional index.
    pub name: HostedColumnName,
    /// Exact required logical cell type.
    pub cell_type: CompareCellType,
    /// Whether `CompareCell::Absent` is permitted for this column.
    pub nullability: ColumnNullability,
}

/// Complete expected schema of one caller-hosted relation validated before Stage-2 execution.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExpectedHostedSchema {
    /// Exact required relation name.
    pub name: HostedRelationName,
    /// Exact required ordered column definitions.
    pub columns: Box<[ExpectedHostedColumn]>,
}

/// One multi-file rule source paired with its per-rule static parameter bindings.
#[derive(Clone, Debug)]
pub struct MultiRuleSourceEntry {
    /// Canonical rule identifier.
    pub name: RuleName,
    /// RyoQL rule source text.
    pub source: RuleSourceText,
    /// Per-rule static parameter bindings.
    pub bindings: ParameterBindings,
}

/// One rule name and typed 2-stage [`MultiQuerySpec`] compiled into a multi-file pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltMultiRuleEntry {
    /// Canonical rule identifier.
    pub name: RuleName,
    /// Typed 2-stage multi-file query specification.
    pub spec: MultiQuerySpec,
}

/// Request compiling a 2-stage multi-file pack from RyoQL sources, typed [`MultiQuerySpec`]s, one [`QueryPlan`], or raw plans.
#[derive(Clone, Debug)]
pub enum CompileMultiRequest {
    /// Lower and compile a fused multi-rule 2-stage pack.
    FromSources {
        /// Ordered multi-file rule sources and parameter bindings.
        rules: Vec<MultiRuleSourceEntry>,
        /// Expected caller-hosted relation schemas validated before Stage-2 execution.
        expected_hosted_schemas: Vec<ExpectedHostedSchema>,
    },
    /// Lower, verify, and compile a fused multi-rule 2-stage pack from typed [`MultiQuerySpec`]s.
    FromBuilt {
        /// Ordered typed multi-file query specifications.
        rules: Vec<BuiltMultiRuleEntry>,
        /// Expected caller-hosted relation schemas validated before Stage-2 execution.
        expected_hosted_schemas: Vec<ExpectedHostedSchema>,
    },
    /// Physically compile one pre-lowered [`QueryPlan`].
    FromQueryPlan {
        /// Pre-lowered query plan.
        query_plan: QueryPlan,
        /// Expected caller-hosted relation schemas.
        expected_hosted_schemas: Vec<ExpectedHostedSchema>,
    },
    /// Physically compile pre-lowered multi-rule Stage-1 and Stage-2 plans.
    FromPlans {
        /// Stage-1 ordinary match plans.
        match_plans: Vec<MatchPlan>,
        /// Caller-assigned pack rule ordinals for `match_plans`.
        match_rule_ordinals: Vec<PackRuleOrdinal>,
        /// Merged Stage-1 extraction plan.
        extract_plan: ExtractPlan,
        /// Stage-2 comparison plans.
        compare_plans: Vec<ComparePlan>,
        /// Caller-assigned pack rule ordinals for `compare_plans`.
        compare_rule_ordinals: Vec<PackRuleOrdinal>,
        /// Expected caller-hosted relation schemas.
        expected_hosted_schemas: Vec<ExpectedHostedSchema>,
    },
}

/// Pure passive compiled 2-stage multi-file executable returned by `QueryUseCase::compile_multi`.
///
/// Every execution-authoritative field is sealed `pub(crate)` so external callers cannot forge
/// or mutate a legitimate compiled 2-stage executable:
/// ```compile_fail
/// use ryo_language::Flag;
/// use ryo_operators::compare::schema::{CompareProgram, ExtractProgram};
/// use ryo_operators::direct_match::schema::DirectProgram;
/// use ryo_engine::inbound::use_cases::query::types::{ClauseCount, CompiledMultiPack, ProgramFingerprint};
/// fn forge(match_program: DirectProgram, extract: ExtractProgram, compare: CompareProgram) -> CompiledMultiPack {
///     CompiledMultiPack { has_match_program: Flag::Lowered, match_program, match_rule_ordinals: Box::new([]), extract, compare, compare_rule_ordinals: Box::new([]), expected_hosted_schemas: Vec::new(), fingerprint: ProgramFingerprint([0_u8; 32]), extract_clauses: ClauseCount(0_usize), compare_clauses: ClauseCount(0_usize) }
/// }
/// ```
/// ```compile_fail
/// use ryo_engine::inbound::use_cases::query::types::CompiledMultiPack;
/// fn swap(mut a: CompiledMultiPack, b: &CompiledMultiPack) { a.match_program = b.match_program().clone(); }
/// ```
/// ```compile_fail
/// use ryo_engine::inbound::use_cases::query::types::CompiledMultiPack;
/// fn swap(mut a: CompiledMultiPack, b: &CompiledMultiPack) { a.match_rule_ordinals = b.match_rule_ordinals().into(); }
/// ```
/// ```compile_fail
/// use ryo_engine::inbound::use_cases::query::types::CompiledMultiPack;
/// fn swap(mut a: CompiledMultiPack, b: &CompiledMultiPack) { a.compare_rule_ordinals = b.compare_rule_ordinals().into(); }
/// ```
/// ```compile_fail
/// use ryo_engine::inbound::use_cases::query::types::CompiledMultiPack;
/// fn swap(mut a: CompiledMultiPack, b: &CompiledMultiPack) { a.expected_hosted_schemas = b.expected_hosted_schemas().to_vec(); }
/// ```
#[derive(Clone, Debug)]
pub struct CompiledMultiPack {
    /// Whether an ordinary Stage-1 match program is present.
    pub(crate) has_match_program: Flag,
    /// Active Stage-1 match program (`empty_program` when extract-only or compare-only).
    pub(crate) match_program: DirectProgram,
    /// Mapping from compiled Stage-1 match rule ordinal to caller pack rule ordinal.
    pub(crate) match_rule_ordinals: Box<[PackRuleOrdinal]>,
    /// Compiled Stage-1 summary extraction program.
    pub(crate) extract: ExtractProgram,
    /// Compiled Stage-2 hash-indexed comparison program.
    pub(crate) compare: CompareProgram,
    /// Mapping from compiled Stage-2 compare rule ordinal to caller pack rule ordinal.
    pub(crate) compare_rule_ordinals: Box<[PackRuleOrdinal]>,
    /// Expected caller-hosted relation schemas validated before Stage-2 execution.
    pub(crate) expected_hosted_schemas: Vec<ExpectedHostedSchema>,
    /// Internally derived SHA-256 fingerprint covering all stages and schemas.
    pub(crate) fingerprint: ProgramFingerprint,
    /// Sealed provider contract digest verified before Stage-1 or Stage-2 execution.
    pub(crate) provider_contract: ProviderContractDigest,
    /// Number of Stage-1 extraction clauses compiled.
    pub(crate) extract_clauses: ClauseCount,
    /// Number of Stage-2 comparison clauses compiled.
    pub(crate) compare_clauses: ClauseCount,
}

/// Explicit Stage-2 comparison policy when one or more Stage-1 files were syntax-rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RejectedFilePolicy {
    /// Exclude syntax-rejected files from `files` and hosted tables before Stage-2 comparison.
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

/// Honest accounting counters for 2-stage multi-file execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultiFileExecutionStats {
    /// Files evaluated by Stage-1 rule matching.
    pub files_executed: FileCount,
    /// Files evaluated by Stage-1 row extraction.
    pub files_extracted: FileCount,
    /// Files rejected by the language parser.
    pub files_rejected: FileCount,
    /// Total Stage-1 summary rows extracted across accepted files.
    pub rows_extracted: ExtractedRowCount,
    /// Number of Stage-2 comparison clauses evaluated.
    pub compare_clauses_executed: ClauseCount,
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

/// Multi-file 2-stage query request carrying compiled pack, source files, hosted tables, and policy.
#[derive(Clone, Debug)]
pub struct MultiFileRequest {
    /// Compiled 2-stage multi-file executable.
    pub program: CompiledMultiPack,
    /// Ordered repository source files to evaluate in Stage 1.
    pub files: Vec<SourceFile>,
    /// Additional corpus files exposed in the built-in `files` table.
    pub additional_files: Vec<CorpusFileMeta>,
    /// Caller-supplied hosted relation tables visible to Stage-2 `compare` clauses.
    pub hosted_tables: Vec<RelationSet>,
    /// Whether to record granular Stage-1 execution counters.
    pub recording: ProfileRecording,
    /// Policy governing Stage-2 comparison when any Stage-1 file is syntax-rejected.
    pub rejected_policy: RejectedFilePolicy,
}

/// Complete 2-stage evaluation report carrying Stage-1 findings, rejections, diagnostics, and Stage-2 hits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiFileReport {
    /// Stage-1 single-file findings in deterministic input order.
    pub files: Vec<FileFindings>,
    /// Stage-1 files rejected by the language parser in deterministic input order.
    pub rejected_files: Vec<RejectedFile>,
    /// Diagnostics collected per file and execution stage in deterministic input order.
    pub diagnostics: Vec<FileDiagnostic>,
    /// Stage-2 deterministically sorted and deduplicated cross-file / hosted-relation hits.
    pub compare_hits: Vec<CompareHit>,
    /// Explicit completeness status of Stage-1 inputs seen by Stage-2 comparison.
    pub completeness: ComparisonCompleteness,
    /// Honest accounting of Stage-1 matching, extraction, rejections, and Stage-2 clauses.
    pub stats: MultiFileExecutionStats,
    /// Optional aggregated Stage-1 execution profile.
    pub profile: RecordedProfile,
}

/// Closed instrumentation point vocabulary for batch query execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueryPoint {
    /// Compile a Stage-1 or 2-stage query pack.
    Compile,
    /// Run a Stage-1 batch or streaming query.
    Run,
    /// Run a 2-stage multi-file query.
    Multi,
}

impl From<QueryPoint> for PointName {
    fn from(point: QueryPoint) -> Self {
        match point {
            QueryPoint::Compile => instrumentation::point_literal(QUERY_COMPILE_POINT.as_bytes()),
            QueryPoint::Run => instrumentation::point_literal(QUERY_RUN_POINT.as_bytes()),
            QueryPoint::Multi => instrumentation::point_literal(QUERY_MULTI_POINT.as_bytes()),
        }
    }
}
