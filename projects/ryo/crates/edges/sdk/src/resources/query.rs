//! `query` resource exposing SDK-owned sealed compilation, execution, validation, and diagnostic contracts.

pub use run::compile::{CompiledMultiFileQuery, CompiledQuery, validate_multi_file_query};
pub use run::errors::RunError;
pub use run::interface::{MultiFileRunEntryServicePort, RunEntryServicePort};
pub use run::multi_types::{
    CompareFinding, CompareHitSpan, ComparisonCompleteness, HostedCell, HostedCellType,
    HostedColumnNullability, HostedColumnSchema, HostedRelationSchema, HostedRow, HostedTable,
    MultiFileQuerySpec, MultiFileRunReport, MultiFileRunRequest, MultiFileStats, QueryParamBinding,
    QueryParamValue, RejectedFilePolicy, ValidatedQuerySummary,
};
pub use run::types::{
    BatchBytes, BatchCache, BatchPath, BatchStats, BoundProvider, ByteOffset, DiagnosticSpan,
    DiagnosticStage, ExecutionWorkers, FileDiagnostic, FileFindings, FileIndex, HitIdentity,
    MatchHit, MultiFileRunConfig, NodeKindCode, ProfileRecording, ProfileSummary,
    ProgramFingerprintDigest, ProviderDescriptor, ProviderName, ProviderRegistry, QueryPackSpec,
    QuerySetting, RecordedProfile, RejectedFile, RuleIndex, RuleSource, RunConfig, RunReport,
    RunRequest, SourceFile,
};

pub(crate) mod run;
