//! Release file-local screen resources before reusing a worker.

use ryo_symbols::lookup::types::TextCount;

/// Release file-local screen resources before reusing a worker.
pub trait ScreenCleanupServicePort {
    /// Clears cached pattern verdicts whose subject `TextId` lies at or above `base_count`,
    /// keeping allocated capacity and base-dictionary hits intact.
    fn clear_ephemeral_words(&mut self, base_count: TextCount);

    /// Releases per-file witness indexes, domain bitsets, and certified node masks immediately
    /// after file evaluation, shrinking oversized buffers back to soft caps.
    fn end_file_and_shrink(&mut self);
}
