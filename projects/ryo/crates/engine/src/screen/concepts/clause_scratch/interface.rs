//! Reset clause caches and release oversized file buffers.

use ryo_table::table::types::Count;

/// Reset clause caches and release oversized file buffers.
pub(crate) trait ClauseScratch {
    /// Clears all per-file clause state and advances the file stamp.
    fn reset_file(&mut self, shape_count: Count, word_count: Count);

    /// Releases oversized per-file clause scratch buffers at file boundaries.
    fn end_file_and_shrink(&mut self);
}
