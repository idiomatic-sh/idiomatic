//! Contract for reusing demand-driven indexes across file reads.

use super::types::ReadIndexes;

/// Maintains per-file indexes while retaining buffer capacity.
pub(crate) trait Model {
    /// Reader bound to the requesting worker.
    type Lines<'i, I: ryo_language::Instruments + 'i>: ReadLines;

    /// Borrow a line reader for the current file.
    fn lines<'i, I>(&self, instruments: &'i I) -> Self::Lines<'i, I>
    where
        I: ryo_language::Instruments;

    /// Empties every index in `indexes` for the next file.
    fn clear(&self, indexes: &mut ReadIndexes);
}

/// Look up byte offsets of lines in the current file.
pub(crate) trait ReadLines {
    /// Build the index once, treating CR, LF and CRLF as single line breaks.
    fn line_starts<'a>(
        &self,
        source: ryo_language::ByteSlice<'_>,
        indexes: &'a mut ReadIndexes,
    ) -> &'a [ryo_language::Offset];
}
