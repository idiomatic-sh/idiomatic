//! The `column_read` contract.

use crate::table::types::CellWord;
use crate::table::types::DirectSlice;
use crate::table::types::RowNumber;
/// A cursor on one column; `Copy`, so a cursor built per cell is a register copy.
pub trait ColumnReadServicePort: Copy {
    /// The cell at a row.
    fn at(&self, row: RowNumber) -> CellWord;

    /// Borrows the contiguous underlying cell slice when reading needs no per-cell translation.
    fn direct_slice(&self) -> DirectSlice<'_>;
}
