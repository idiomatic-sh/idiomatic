//! Invalidate the previous file's prefix results.
use crate::prefix::types::PrefixEpoch;

/// Advance the exclusive file loan at scan and file boundaries.
pub(in crate::run) trait PrefixEpochServicePort {
    /// Advance the file epoch in constant time except on 32-bit wraparound.
    /// On wrap, invalidate every matcher and span stamp before reusing epoch one.
    fn bump_file_epoch(&mut self) -> PrefixEpoch;
    /// Discard the current file while retaining allocations for reuse.
    fn clear_file(&mut self);
    /// Drop oversized file buffers without expiring the request's dispatch cache.
    fn end_file_and_shrink(&mut self);
    /// Expire both the current file and the request's dispatch decisions.
    fn clear_request(&mut self);
}
