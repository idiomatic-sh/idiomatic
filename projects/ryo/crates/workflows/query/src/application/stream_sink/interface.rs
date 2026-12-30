//! Service contract forwarding mid-file streaming hit chunks to cache spills and the caller sink.

use super::errors::StreamSinkError;
use super::types::{StreamCacheSession, StreamCommitInput, StreamFileIndex};
use crate::outbound::cache::types::CacheByteCount;
use ryo_operators::direct_match::interface::DirectHitSinkServicePort;

/// Per-worker mid-file streaming hit sink forwarding chunks to warm-cache spills and caller sinks.
pub(crate) trait StreamSinkServicePort: DirectHitSinkServicePort + Send {
    /// Reset per-file routing state before running one streaming file walk.
    fn begin_file(
        &mut self,
        file_index: StreamFileIndex,
        source_len: CacheByteCount,
        cache_session: StreamCacheSession,
    );

    /// Finalize a completed streaming file walk, committing any active spill or direct cache entry.
    ///
    /// # Errors
    /// Returns [`StreamSinkError`] if a mid-file chunk or final cache commit failed.
    fn finish_file(&mut self, commit: StreamCommitInput<'_>) -> Result<(), StreamSinkError>;

    /// Reset per-file state after an aborted walk and surface any captured sink or cache failure.
    ///
    /// # Errors
    /// Returns [`StreamSinkError`] if a mid-file chunk failed in the cache spill or caller sink.
    fn abort_file(&mut self) -> Result<(), StreamSinkError>;
}
