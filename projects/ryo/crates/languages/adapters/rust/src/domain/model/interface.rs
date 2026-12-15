//! Contract for reusing demand-driven indexes across file reads.

use super::types::ReadIndexes;

/// Maintains per-file indexes while retaining buffer capacity.
pub(crate) trait ModelServicePort {
    /// Empties every index in `indexes` for the next file.
    fn clear(&self, indexes: &mut ReadIndexes);

    /// Build the index once, treating CR, LF and CRLF as single line breaks.
    fn line_starts<'a>(
        &self,
        source: ryo_language::ByteSlice<'_>,
        indexes: &'a mut ReadIndexes,
    ) -> &'a [ryo_language::Offset];
}
