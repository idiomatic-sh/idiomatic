//! Contract for resetting per-file read indexes between files.
use super::types::{LineStarts, ReadIndexes, ShapeTable};
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::author::types::ByteSlice;

/// Resets per-file read indexes while retaining buffer capacity.
pub(crate) trait ModelServicePort: Clone + Send + Sync + 'static {
    /// Worker recorder shared by the line and shape readers.
    type Instruments: InstrumentsPort;
    /// Empties every index in `indexes` for the next file.
    fn clear(&self, indexes: &mut ReadIndexes);

    /// Empties `shapes` and releases oversized allocations back to their soft caps.
    fn release_shapes(&self, shapes: &mut ShapeTable);

    /// Empties `lines` and releases oversized allocations back to their soft cap.
    fn release_lines(&self, lines: &mut LineStarts);
    /// Replace old offsets with zero and every following line start, folding CRLF pairs.
    fn line_starts(&self, source: ByteSlice<'_>, starts: &mut LineStarts);
}
