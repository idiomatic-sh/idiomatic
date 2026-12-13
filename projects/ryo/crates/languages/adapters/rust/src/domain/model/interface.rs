//! Contract for reusing demand-driven indexes across file reads.

use super::types::ReadIndexes;

/// Look up byte offsets of lines in the current file.
pub(crate) trait Model {
    /// Clear file-local indexes and retain their allocations.
    fn clear(&self, indexes: &mut ReadIndexes);
    /// Build the index once, treating CR, LF and CRLF as single line breaks.
    fn line_starts<'a>(
        &self,
        source: ryo_language::ByteSlice<'_>,
        indexes: &'a mut ReadIndexes,
    ) -> &'a [ryo_language::Offset];
}
