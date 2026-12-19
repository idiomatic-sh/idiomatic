//! Contract for reusing demand-driven indexes across file reads.
use super::types::ReadIndexes;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;

/// Maintains per-file indexes while retaining buffer capacity.
pub(crate) trait ModelServicePort {
    /// Empties every index in `indexes` for the next file.
    fn clear(&self, indexes: &mut ReadIndexes);

    /// Build the index once, treating CR, LF and CRLF as single line breaks.
    fn line_starts<'a>(&self, source: ByteSlice<'_>, indexes: &'a mut ReadIndexes) -> &'a [Offset];
}
