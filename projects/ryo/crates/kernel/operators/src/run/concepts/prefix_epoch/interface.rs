//! Invalidate the previous file's prefix results.
use crate::prefix::types::PrefixEpoch;

/// Advance the exclusive file loan at scan and file boundaries.
pub(in crate::run) trait PrefixEpochServicePort {
    /// Advance the file epoch in constant time except on 32-bit wraparound.
    /// On wrap, invalidate every matcher and span stamp before reusing epoch one.
    fn bump_file_epoch(self) -> PrefixEpoch;
}
