//! `query` resource exposing SDK-owned compilation, execution, and diagnostic contracts.

pub use run::errors::RunError;
pub use run::interface::{FileLoaderServicePort, QuerySinkServicePort, RunEntryServicePort};
pub use run::types::{
    BatchBytes, BatchCache, BatchPath, BatchStats, ByteOffset, CacheDisposition, CacheLoadOutcome,
    CompareCellEntry, CompareFinding, CompareHitSpan, ComparisonCompleteness,
    CompiledMultiFileQuery, CompiledQuery, CorpusFileMeta, DiagnosticSpan, DiagnosticStage,
    ExecutionWorkers, FileContextMeta, FileDelivery, FileDiagnostic, FileFindings, FileIndex,
    HitIdentity, HostedCell, HostedCellType, HostedColumnNullability, HostedColumnSpec,
    HostedRelationSpec, HostedRow, HostedTable, LoadedSourceFile, MatchHit, MultiFilePackSpec,
    MultiFileRuleSpec, MultiFileRunReport, MultiFileRunRequest, MultiFileStats, NodeKindCode,
    ProfileRecording, ProfileSummary, ProgramFingerprintDigest, ProviderDescriptor, ProviderName,
    ProviderRegistry, QueryModule, QueryPackSpec, QueryParamBinding, QueryParamValue, QuerySetting,
    RecordedProfile, RejectedFile, RejectedFilePolicy, RuleIndex, RuleSource, RunReport,
    RunRequest, ScreeningPolicy, SdkByteCount, SdkCellNumber, SdkCellText, SdkClauseCount,
    SdkColumnName, SdkCorpusBytes, SdkDispatchCount, SdkDurationNanos, SdkExtractedRows,
    SdkFileCount, SdkFileModule, SdkHitChunk, SdkHitCount, SdkLineCount, SdkModuleName,
    SdkModuleSource, SdkNodeCount, SdkParamName, SdkRelationName, SdkRuleCount, SdkRuleName,
    SdkRuleSource, SdkSettingKey, SdkSettingValue, SdkSettings, SdkSyntaxKindName, SourceFile,
    StreamFileEntry, StreamRunReport, StreamRunRequest,
};
pub use ryo_language::{Flag, SyntaxAcceptance};
pub use ryo_operators::direct_match::schema::ProgramProfile;
pub use ryo_plan::pattern_plan::types::PlanProfile;

pub(crate) mod run;
