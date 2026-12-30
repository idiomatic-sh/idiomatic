//! Failures emitted when loading, validating, or persisting the packed warm cache.

/// Failure emitted when loading, validating, or persisting the packed warm cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CacheError {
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
