//! Failure types for batch structural query execution.

use ryo_language::connection::errors::WalkError;
use ryo_operators::compare::errors::CompareCompileError;
use ryo_operators::direct_match::errors::DirectCompileError;

/// Failure emitted while sealing a compiled Stage-1 or 2-stage query against a provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SealedCompileError {
    /// The language provider returned an empty or whitespace-only `provider_identity()`.
    #[error("provider_identity() must be non-empty for warm-cache isolation")]
    EmptyProviderIdentity,
    /// Stage-1 physical direct-match compilation failed.
    #[error(transparent)]
    Direct(#[from] DirectCompileError),
    /// Stage-2 extraction or comparison physical compilation failed.
    #[error(transparent)]
    Compare(#[from] CompareCompileError),
}

/// Failure emitted when loading, validating, or persisting the packed warm cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CacheError {
    /// Reading an existing warm cache file failed due to an I/O error.
    #[error("failed to read warm cache file")]
    ReadIo,
    /// Creating or atomically renaming the warm cache file failed due to an I/O error.
    #[error("failed to persist warm cache file")]
    WriteIo,
    /// A warm cache payload exceeded configured byte, entry, path, or hit limits.
    #[error("warm cache payload exceeded configured bounds")]
    LimitExceeded,
    /// A warm cache file had invalid framing, fingerprint, checksum, or hit bounds.
    #[error("warm cache payload is corrupt or incompatible")]
    Corrupt,
    /// A warm cache file contained duplicate content keys.
    #[error("warm cache payload contained a duplicate key")]
    DuplicateKey,
    /// Serializing a cache count or ordinal would overflow its wire width.
    #[error("warm cache serialization count or ordinal overflowed")]
    EncodingOverflow,
    /// Timed out acquiring the exclusive cross-process cache publication lock.
    #[error("timed out acquiring exclusive warm cache lock")]
    LockTimeout,
}

/// Failure emitted when a batch query request is refused or encounters a fatal error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum QueryError {
    /// The caller supplied an empty file batch.
    #[error("query batch must contain at least one source file")]
    EmptyFiles,
    /// A parser, tree, or policy failure aborted batch execution.
    #[error("batch walk failed: {0}")]
    Walk(#[from] WalkError),
    /// Warm cache reading, validation, or atomic persistence failed.
    #[error("warm cache failed: {0}")]
    Cache(#[from] CacheError),
    /// An execution worker panicked while evaluating a source file.
    #[error("execution worker panicked")]
    WorkerPanicked,
    /// Caller-supplied file loader failed to read a batch file.
    #[error("batch file loader failed")]
    LoaderFailed,
    /// Caller-supplied streaming findings sink rejected a delivered file outcome.
    #[error("batch query findings sink failed")]
    SinkFailed,
}
