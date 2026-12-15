//! The `table_fill` contract.

use crate::table::types::CellWord;
/// Column sink that lends spare storage to a filler and accepts its completed columns.
pub trait TableFillServicePort {
    /// Takes ownership of a cleared spare vector so the filler can reuse its capacity.
    fn take(&mut self) -> Vec<CellWord>;
    /// Hands the filled column back as the shape's next column; it becomes the table's with no copy.
    fn column(&mut self, cells: Vec<CellWord>);
}
