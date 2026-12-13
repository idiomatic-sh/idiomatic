//! Shared row and batch output contracts.
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellWord, ColumnNumber, ColumnRead, RowNumber, StoredRead, TableColumns};
/// Select and append complete rows without allocating a row buffer.
pub(crate) trait FilteredRows {
    /// Visit all addressable source rows in order, appending only hits.
    fn copy_matching(
        &self,
        source: &impl StoredRead,
        columns: &[impl ColumnRead],
        writer: &mut impl RowWrite,
        keep: impl FnMut(RowNumber) -> ryo_table::RowHit,
    ) -> Result<(), OperatorFault>;
}

/// Write rows or gathered/appended batches without taking ownership of column cell vectors.
pub(crate) trait RowWrite {
    /// Append one row of cells.
    fn row(&mut self, cells: &[CellWord]);

    /// Gather selected rows and columns from `from`.
    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]);

    /// Append every row from `from`.
    fn append(&mut self, from: &impl TableColumns);
}

impl<W> RowWrite for W
where
    W: ryo_table::TableWrite,
{
    #[inline]
    fn row(&mut self, cells: &[CellWord]) {
        ryo_table::TableWrite::row(self, cells);
    }

    #[inline]
    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]) {
        ryo_table::TableWrite::gather(self, from, rows, columns);
    }

    #[inline]
    fn append(&mut self, from: &impl TableColumns) {
        ryo_table::TableWrite::append(self, from);
    }
}
