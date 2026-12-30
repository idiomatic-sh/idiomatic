//! Failures emitted while coordinating single-file, streaming, or 2-stage multi-file batches.

use crate::outbound::cache::errors::CacheError;
use ryo_language::connection::errors::WalkError;
use ryo_operators::compare::errors::CompareExecError;

/// Failure raised while executing a single-file, streaming, or 2-stage multi-file batch.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum BatchError {
    /// Caller supplied zero files in a single-file or streaming batch.
    #[error("batch must contain at least one source file")]
    EmptyFiles,
    /// Parser, tree walk, or evaluator failed.
    #[error("batch walk failed: {0}")]
    Walk(#[from] WalkError),
    /// Warm cache open, probe, replay, spill, record, or flush failed.
    #[error("batch cache operation failed: {0}")]
    Cache(#[from] CacheError),
    /// One or more worker threads panicked during execution.
    #[error("batch worker panicked")]
    WorkerPanicked,
    /// Streaming file loader failed to read source bytes.
    #[error("batch file loader failed")]
    LoaderFailed,
    /// Streaming findings sink rejected a delivered chunk or file.
    #[error("batch findings sink failed")]
    SinkFailed,
    /// Byte length or count overflowed encoding width.
    #[error("batch count or byte length overflowed encoding width")]
    EncodingOverflow,
    /// Hosted or extracted relation used the reserved built-in `files` name.
    #[error("relation name `files` is reserved for the built-in files table")]
    ReservedRelationName,
    /// Duplicate relation table name supplied to Stage-2 comparison.
    #[error("duplicate relation name supplied to multi-file comparison")]
    DuplicateRelationName,
    /// Hosted relation declared blank/duplicate column names or ragged row width.
    #[error("hosted relation schema or row width is invalid")]
    InvalidHostedRelation,
    /// Hosted relation disagreed with compiled expected schema, cell type, nullability, or spans.
    #[error("hosted relation schema, cell type, nullability, or span bounds mismatch")]
    HostedSchemaMismatch,
    /// Duplicate file path identity supplied across batch and additional corpus files.
    #[error("duplicate file path supplied to multi-file comparison")]
    DuplicateFilePath,
    /// Stage-2 refused under `FailComparison` because one or more Stage-1 files were rejected.
    #[error("Stage-2 comparison refused because Stage-1 rejected files")]
    IncompleteStageOne,
    /// Stage-2 comparison execution failed.
    #[error("cross-file comparison failed: {0}")]
    Compare(#[from] CompareExecError),
}
