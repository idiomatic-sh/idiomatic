//! `query` resource exposing SDK-owned compilation, execution, and diagnostic contracts.

pub use run::errors::RunError;
pub use run::interface::{FileLoaderServicePort, QuerySinkServicePort, RunEntryServicePort};
pub use run::types::{
    BatchBytes, BatchCache, BatchPath, BatchStats, BuiltMultiQueryPackSpec, BuiltMultiQueryRule,
    BuiltQueryPackSpec, BuiltQueryRule, ByteOffset, CacheDisposition, CacheLoadOutcome,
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
pub use ryo_plan::query_builder::errors::QueryBuildError;
pub use ryo_plan::query_builder::types::{
    CaptureBinding, ColumnName, CompareBindingSpec, CompareClauseSpec, CompareDistinctSpec,
    CompareEmitAnchorSpec, CompareEmitFieldSpec, ComparePredSpec, CompareValueExpr, ContextAxis,
    ContextEdge, ContextPath, DirectiveArg, EdgeSeal, ElementAnchor, EmitBound, EmitExtent,
    ExtractCellExpr, ExtractClauseSpec, ExtractColumnSpec, FactComparison, FactCondition,
    FactDisjunction, FactExpr, FactInlineTest, FactProperty, FactSeries, FileAnchor, FileFilter,
    FileFlagFilter, FileTest, FlowOccurrence, FlowSelection, FlowSelectorSpec, FlowStepOperator,
    GlobPattern, KindName, KindSelection, LexicalTest, LineAnchor, LineEdge, LineEdgeAxis,
    LineNumber, LineScope, LiteralText, MatchQueryStage, MultiQuerySpec, NodeAnchor, NodeTest,
    OperatorName, OrderComparison, PathQuerySpec, QueryCaptureName, QueryClause, QueryEdgeKeySpec,
    QueryFieldName, QueryInt, QueryRegex, QueryRelationName, QueryRepeatCount, QuerySpec,
    RegexPolarity, RuleArm, SetMembership, Shape, SuppressionPolicy, SuppressionScope, TokenAnchor,
    WrapperBranchSpec, WrapperFieldSpec,
};
pub use ryo_relations::description::schema::FlowOperator;
pub use ryo_relations::description::types::SyntaxProperty;

pub(crate) mod run;
