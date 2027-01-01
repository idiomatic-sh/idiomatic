//! Outbound contract for content-addressed warm-cache storage, lazy replay, and atomic merge.

use super::errors::CacheError;
use super::types::{
    BatchToken, CacheBatchOpened, CacheByteCount, CacheEntryPath, CacheKey, CacheOpenRequest,
    CacheProbe, CacheReplayStep, CachedOutcome, DiskSourceFile, ReplayToken, SpillToken,
    StreamSpillCommit,
};
use ryo_operators::direct_match::schema::DirectHit;
use std::path::Path;

/// Outbound port providing content-addressed warm-cache batch sessions with lazy chunked replay.
pub(crate) trait CacheOutboundPort: Send + Sync {
    /// Open a warm-cache batch session for `request` (lazy index load without decoding hit vectors).
    ///
    /// # Errors
    /// Returns [`CacheError`] when an existing cache file cannot be read, verified, or exceeds bounds.
    fn open_batch(&self, request: CacheOpenRequest) -> Result<CacheBatchOpened, CacheError>;

    /// Probe whether `key` exists in `batch` without decoding hits.
    ///
    /// # Errors
    /// Returns [`CacheError`] when `batch` is unknown or already closed.
    fn probe(&self, batch: BatchToken, key: &CacheKey) -> Result<CacheProbe, CacheError>;

    /// Open a pull-based chunked replay cursor for `key` inside `batch`.
    ///
    /// # Errors
    /// Returns [`CacheError`] when `batch` is unknown, `key` is absent, or stored bounds are invalid.
    fn open_replay(&self, batch: BatchToken, key: &CacheKey) -> Result<ReplayToken, CacheError>;

    /// Pull the next bounded hit chunk or final completion from replay cursor `replay`.
    ///
    /// # Errors
    /// Returns [`CacheError`] on read I/O failure, corrupt wire data, or unknown token.
    fn next_replay_step(
        &self,
        batch: BatchToken,
        replay: ReplayToken,
    ) -> Result<CacheReplayStep, CacheError>;

    /// Begin a temporary per-file hit-spill stream for a mega-hit live file inside `batch`.
    ///
    /// # Errors
    /// Returns [`CacheError`] when backing spill creation fails or caching is disabled.
    fn begin_hit_spill(
        &self,
        batch: BatchToken,
        source_len: CacheByteCount,
    ) -> Result<SpillToken, CacheError>;

    /// Append one validated chunk of `DirectHit` records to an active hit-spill stream.
    ///
    /// # Errors
    /// Returns [`CacheError`] when a hit violates bounds, limits are exceeded, or write fails.
    fn append_spill_hits(
        &self,
        batch: BatchToken,
        spill: SpillToken,
        hits: &[DirectHit],
    ) -> Result<(), CacheError>;

    /// Commit a completed per-file hit-spill stream into `batch`'s pending merge table.
    ///
    /// # Errors
    /// Returns [`CacheError`] when key/diagnostics fail validation or staging I/O fails.
    fn commit_hit_spill(
        &self,
        batch: BatchToken,
        spill: SpillToken,
        commit: StreamSpillCommit,
    ) -> Result<(), CacheError>;

    /// Discard an uncommitted per-file hit-spill stream and release its backing descriptor.
    fn discard_hit_spill(&self, batch: BatchToken, spill: SpillToken);

    /// Stage one live-evaluated file outcome for atomic merge publication on flush.
    ///
    /// # Errors
    /// Returns [`CacheError`] when `key` or `outcome` violates bounds or staging I/O fails.
    fn record_outcome(
        &self,
        batch: BatchToken,
        key: CacheKey,
        outcome: &CachedOutcome,
    ) -> Result<(), CacheError>;

    /// Atomically merge-publish all staged updates in `batch` and release its resources.
    ///
    /// # Errors
    /// Returns [`CacheError`] if locking, merge-writing, or atomic replacement fails.
    fn flush_batch(&self, batch: BatchToken) -> Result<(), CacheError>;

    /// Discard an aborted batch session and release all open file handles and temporary spills.
    fn discard_batch(&self, batch: BatchToken);

    /// Read one size-capped source file from `root` joined with `relative` path.
    ///
    /// # Errors
    /// Returns [`CacheError::ReadIo`] or [`CacheError::LimitExceeded`] when reading fails or exceeds limits.
    fn read_disk_source(
        &self,
        root: &Path,
        relative: &CacheEntryPath,
    ) -> Result<DiskSourceFile, CacheError>;

    /// Probe on-disk byte size for LPT scheduling (`0` when metadata cannot be read).
    fn stat_disk_bytes(&self, root: &Path, relative: &CacheEntryPath) -> CacheByteCount;
}
