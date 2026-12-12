//! Contract for resetting per-file read indexes between files.

use super::types::{ReadIndexes, ShapeTable};
use ryo_language::Offset;

/// Resets per-file read indexes while retaining buffer capacity.
pub(crate) trait Model {
    /// Per-file line index builder.
    type Lines<'i, I: ryo_language::Instruments + 'i>: IndexLines;
    /// Bind a line index builder to the current worker.
    fn line_index<'i, I>(&self, instruments: &'i I) -> Self::Lines<'i, I>
    where
        I: ryo_language::Instruments;

    /// Empties every index in `indexes` for the next file.
    fn clear(&self, indexes: &mut ReadIndexes);

    /// Empties `shapes` and releases oversized allocations back to their soft caps.
    fn release_shapes(&self, shapes: &mut ShapeTable);

    /// Empties `lines` and releases oversized allocations back to their soft cap.
    fn release_lines(&self, lines: &mut Vec<Offset>);
}

/// Index a file for source coordinate lookups.
pub(crate) trait IndexLines {
    /// Replace old offsets with zero and every following line start, folding CRLF pairs.
    fn line_starts(&self, source: ryo_language::ByteSlice<'_>, starts: &mut Vec<Offset>);
}
