//! Public failure enum for batch compilation, single-file, streaming, and multi-file querying.

use ryo_language::connection::errors::WalkError;
use ryo_operators::compare::errors::{CompareCompileError, CompareExecError};
use ryo_operators::direct_match::errors::DirectCompileError;

/// Failure emitted when compiling or executing a single-file, streaming, or multi-file query.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum QueryError {
    /// The caller supplied an empty file batch.
    #[error("query batch must contain at least one source file")]
    EmptyFiles,
    /// A parser, tree, or policy failure aborted batch execution.
    #[error("batch walk failed: {0}")]
    Walk(#[from] WalkError),
    /// Reading an existing warm cache file failed due to an I/O error.
    #[error("failed to read warm cache file")]
    CacheReadIo,
    /// Creating or atomically renaming the warm cache file failed due to an I/O error.
    #[error("failed to persist warm cache file")]
    CacheWriteIo,
    /// A warm cache payload exceeded configured byte, entry, path, or hit limits.
    #[error("warm cache payload exceeded configured bounds")]
    CacheLimitExceeded,
    /// A warm cache file had invalid framing, fingerprint, checksum, or hit bounds.
    #[error("warm cache payload is corrupt or incompatible")]
    CacheCorrupt,
    /// A warm cache file contained duplicate content keys.
    #[error("warm cache payload contained a duplicate key")]
    CacheDuplicateKey,
    /// Serializing a cache or corpus count overflowed its encoding width.
    #[error("encoding count or ordinal overflowed")]
    EncodingOverflow,
    /// Timed out acquiring the exclusive cross-process cache publication lock.
    #[error("timed out acquiring exclusive warm cache lock")]
    CacheLockTimeout,
    /// An execution worker panicked while evaluating a source file.
    #[error("execution worker panicked")]
    WorkerPanicked,
    /// Caller-supplied file loader failed to read a batch file.
    #[error("batch file loader failed")]
    LoaderFailed,
    /// Caller-supplied streaming findings sink rejected a delivered file outcome.
    #[error("batch query findings sink failed")]
    SinkFailed,
    /// The language provider returned an empty or whitespace-only `provider_identity()`.
    #[error("provider_identity() must be non-empty for warm-cache isolation")]
    EmptyProviderIdentity,
    /// Rule pack contained zero rules.
    #[error("query pack must contain at least one rule")]
    EmptyRulePack,
    /// A rule declared a blank name or blank RyoQL source.
    #[error("rule name and source must not be blank")]
    BlankRule,
    /// Provider vocabulary `node_kinds` exceeded its declared kinds list length.
    #[error("provider vocabulary node_kinds exceeds kinds length")]
    InvalidVocabulary,
    /// Stage-1 RyoQL pattern planning failed.
    #[error("stage-1 query pattern planning failed")]
    PatternPlanFailed,
    /// Multi-stage RyoQL compare planning failed.
    #[error("multi-stage query planning failed")]
    ComparePlanFailed,
    /// Two rules extracted the same relation name with incompatible schemas.
    #[error("conflicting extracted relation schema across rules")]
    ConflictingExtractSchema,
    /// Stage-1 physical direct-match compilation failed.
    #[error(transparent)]
    DirectCompile(#[from] DirectCompileError),
    /// Stage-2 extraction or comparison physical compilation failed.
    #[error(transparent)]
    CompareCompile(#[from] CompareCompileError),
    /// Stage-2 comparison execution failed.
    #[error("cross-file comparison failed: {0}")]
    CompareExec(#[from] CompareExecError),
    /// An extracted or hosted relation used the reserved built-in name `files`.
    #[error("relation name `files` is reserved for the built-in files table")]
    ReservedRelationName,
    /// Two extracted or hosted relations declared the same name.
    #[error("duplicate relation name supplied to multi-file comparison")]
    DuplicateRelationName,
    /// A hosted relation declared a blank/duplicate column name or mismatched row width.
    #[error("hosted relation schema or row width is invalid")]
    InvalidHostedRelation,
    /// A caller-supplied hosted table disagreed with the compiled expected relation schema.
    #[error(
        "hosted relation schema, column order, cell type, nullability, or span bounds mismatch"
    )]
    HostedSchemaMismatch,
    /// Stage-2 comparison refused to run under `FailComparison` because Stage 1 rejected files.
    #[error("Stage-2 comparison refused because one or more Stage-1 files were syntax-rejected")]
    IncompleteStageOne,
    /// Two entries in the batch declared the same file path identity.
    #[error("duplicate file path supplied to multi-file comparison")]
    DuplicateFilePath,
    /// A compiled pack was executed against a workflow bound to a different provider contract.
    #[error("compiled pack provider contract does not match executing workflow")]
    ProviderContractMismatch,
    /// Multi-file rule ordinal map length did not match compiled Stage-1 or Stage-2 plan count.
    #[error("rule ordinal map length does not match compiled plan count")]
    RuleOrdinalMismatch,
}
