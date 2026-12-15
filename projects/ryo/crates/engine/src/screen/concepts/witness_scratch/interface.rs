//! Lifetime of per-file witness memo tables.

use ryo_table::table::types::Count;

/// Lifetime of per-file witness memo tables.
pub(crate) trait WitnessScratch {
    /// Resets all file-local evaluation state while preserving `tag_cache` across files.
    fn reset_file(&mut self, need_count: Count, domain_count: Count, fact_count: Count);
    /// Releases per-file witness indexes and bitsets immediately after file evaluation, shrinking
    /// only buffers that grew past soft caps while preserving `tag_cache` across files.
    fn end_file_and_shrink(&mut self);
}
