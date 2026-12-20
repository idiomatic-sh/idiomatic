//! The `table_write` contract.

use crate::table::types::CellColumn;
use crate::table::types::CellWord;
use crate::table::types::RowCount;
/// Writing one table, per set: a writer is filled by whole rows (`row`) or by columns: `gather`/`append` fill its
/// first columns from a source and `column` adds each further whole column, moved in (build 139's extend,
/// span-between, span-bounds, replace: finish.rs:2072-2089, :2253-2303).
pub trait TableWriteServicePort {
    /// The table the writer finishes into.
    type Table;
    /// Appends one row.
    fn row(&mut self, cells: &[CellWord]);
    /// Moves the completed vector into the next column, as out.cols.push(col) does in finish.rs:2257–2263.
    /// M16 places those cells in the store (mechanisms.md:455–457). Taking the Vec avoids a second payload copy.
    fn column(&mut self, cells: CellColumn);
    /// Append selected rows supplied in destination column order.
    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    );
    /// Append whole columns in order. The row count also covers zero-width inputs.
    fn append(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    );
    /// Ends the write and answers the table.
    fn finish(self) -> Self::Table;
}
