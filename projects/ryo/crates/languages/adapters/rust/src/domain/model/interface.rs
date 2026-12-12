//! Contract for resetting per-file read indexes between files.

use super::types::{ReadIndexes, ShapeTable};
use ryo_language::Offset;

/// Resets per-file read indexes while retaining bounded buffer capacity.
pub(crate) trait Model {
    /// Empties every index in `indexes` for the next file.
    fn clear(&self, indexes: &mut ReadIndexes);

    /// Empties `shapes` and releases oversized allocations back to their soft caps.
    fn release_shapes(&self, shapes: &mut ShapeTable);

    /// Empties `line_starts` and releases oversized allocations back to their soft cap.
    fn release_line_starts(&self, line_starts: &mut Vec<Offset>);
}
