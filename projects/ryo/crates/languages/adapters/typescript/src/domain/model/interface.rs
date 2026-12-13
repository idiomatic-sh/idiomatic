//! Contract for resetting per-file read indexes between files.

use super::types::{ReadIndexes, ShapeTable};
use ryo_language::Offset;

/// Resets per-file read indexes while retaining buffer capacity.
pub(crate) trait Model {
    /// Key operations shared by batches and retained index cleanup.
    type Keys: ryo_language::Keys;
    /// Borrow this model's selected key operations.
    fn keys(&self) -> &Self::Keys;
    /// Line indexer bound to the worker recorder.
    type Lines: IndexLines;
    /// Bind line indexing to this model's worker.
    fn lines(&self) -> Self::Lines;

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
