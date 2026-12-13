//! Borrow and inspect live table views.
use crate::tables::concepts::worker_column::types::WorkerColumn;
use ryo_table::{CellWord, ColumnNumber, MatchedRows, RowCount, RowNumber, Shape};

/// Borrow a live worker table.
pub(crate) trait TableView {
    /// Storage borrowed by this handle.
    type Inner: TableLookup;
    /// Borrows the inner table storage if still attached.
    #[must_use = "discarding the inner reference drops the table view"]
    fn inner(&self) -> Option<&Self::Inner>;
    /// Returns the row count of this `WorkerTable`.
    #[must_use = "discarding the row count ignores table length"]
    fn row_count(&self) -> RowCount;
}

/// Query a borrowed table.
pub(crate) trait TableLookup {
    /// Borrows the declared `Shape` of this table backing.
    fn shape(&self) -> &Shape;

    /// Reads one cell from this table backing.
    fn cell_at(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
    /// Opens a `WorkerColumn` cursor for `column` on this table backing.
    fn column_at(&self, column: ColumnNumber) -> WorkerColumn<'_>;
    /// Borrow all matching rows in storage order.
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_>;
}
