//! Failures emitted while forwarding mid-file streaming chunks to cache spills or the caller sink.

use crate::outbound::cache::errors::CacheError;

/// Failure captured while streaming mid-file hit chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum StreamSinkError {
    /// Opening or appending to the warm-cache hit-spill stream failed.
    #[error("streaming hit-spill cache operation failed: {0}")]
    Cache(#[from] CacheError),
    /// The caller-supplied streaming findings sink rejected a mid-file chunk.
    #[error("streaming caller findings sink failed")]
    SinkFailed,
}
