//! `query` resource exposing SDK-owned sealed compilation, execution, validation, and diagnostic contracts.

pub use run::compile::{CompiledMultiFileQuery, CompiledQuery, validate_multi_file_query};
pub use run::errors::RunError;
pub use run::interface::{
    FileLoaderPort, MultiFileRunEntryServicePort, QuerySinkPort, RunEntryServicePort,
    StreamRunEntryServicePort,
};
pub use run::multi_types::{
    CompareFinding, CompareHitSpan, ComparisonCompleteness, CorpusFileMeta, HostedCell,
    HostedCellType, HostedColumnNullability, HostedColumnSchema, HostedRelationSchema, HostedRow,
    HostedTable, MultiFilePackSpec, MultiFileQuerySpec, MultiFileRuleSpec, MultiFileRunReport,
    MultiFileRunRequest, MultiFileStats, QueryParamBinding, QueryParamValue, RejectedFilePolicy,
    ValidatedQuerySummary,
};
pub use run::stream_types::{
    CacheDisposition, CacheLoadOutcome, DetailedRecordedProfile, FileContextMeta, FileDelivery,
    LoadedSourceFile, QueryModule, StreamFileEntry, StreamRunReport, StreamRunRequest,
};
pub use run::types::{
    BatchBytes, BatchCache, BatchPath, BatchStats, BoundProvider, ByteOffset, DiagnosticSpan,
    DiagnosticStage, ExecutionWorkers, FileDiagnostic, FileFindings, FileIndex, HitIdentity,
    MatchHit, MultiFileRunConfig, NodeKindCode, ProfileRecording, ProfileSummary,
    ProgramFingerprintDigest, ProviderDescriptor, ProviderName, ProviderRegistry, QueryPackSpec,
    QuerySetting, RecordedProfile, RejectedFile, RuleIndex, RuleSource, RunConfig, RunReport,
    RunRequest, SourceFile,
};
pub use ryo_language as language;
pub use ryo_language::{Flag, SyntaxAcceptance};
pub use ryo_operators::direct_match::schema::{ExecutionProfile, ProgramProfile, ScreenMode};
pub use ryo_plan::pattern_plan::types::PlanProfile;
pub use ryo_query::inbound::use_cases::query::multi_file::count_logical_lines;

pub(crate) mod run;
