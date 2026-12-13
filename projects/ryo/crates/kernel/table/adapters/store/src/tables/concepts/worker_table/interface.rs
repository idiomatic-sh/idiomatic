//! Construction, lifetime and lookup contracts for worker tables.
use super::types::{FilledInner, OwnedInner, WorkerTable, WorkerTableInner};
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::population::types::Population;
use crate::tables::concepts::worker_column::types::WorkerColumn;
use ryo_table::{CellWord, ColumnNumber, Count, MatchedRows, RowCount, RowNumber, Shape};
use std::rc::Rc;

/// Recycle language-provider buffers within the pool budget.
pub(crate) trait FillColumns {
    /// Acquires up to `width` reusable columns from this worker's bounded `ColumnPool` for a fill.
    #[must_use = "discarding taken fill columns drops their retained capacity"]
    fn take_fill_columns(&self, width: Count) -> Vec<Vec<CellWord>>;
    /// Returns released fill columns through this worker's bounded `ColumnPool`, dropping
    /// zero-capacity and giant outlier columns (`capacity > MAX_SPARE_COLUMN_CAP`) directly.
    fn return_fill_columns(&self, columns: Vec<Vec<CellWord>>);
}

/// Borrow a live worker table.
pub(crate) trait TableView<P: ColumnPool, I> {
    /// Borrows the inner table storage if still attached.
    #[must_use = "discarding the inner reference drops the table view"]
    fn inner(&self) -> Option<&WorkerTableInner<P, I>>;
    /// Returns the row count of this `WorkerTable`.
    #[must_use = "discarding the row count ignores table length"]
    fn row_count(&self) -> RowCount;
}

/// Bind table storage to its allocating worker.
pub(crate) trait TableHandles<P: ColumnPool, I> {
    /// Wraps computed columns in a `WorkerTable`.
    #[must_use = "discarding the table handle drops its pooled columns"]
    fn wrap_owned(
        self: &Rc<Self>,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
    ) -> WorkerTable<P, I>;
    /// Wraps computed or retained columns in a `WorkerTable`, carrying `retained_cells` for pool release.
    #[must_use = "discarding the table handle drops its owned columns"]
    fn wrap_owned_with_retained(
        self: &Rc<Self>,
        shape: Shape,
        rows: RowCount,
        columns: Vec<Vec<CellWord>>,
        retained_cells: Count,
    ) -> WorkerTable<P, I>;
    /// Wraps a shared `FilledInner` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops the filled table view"]
    fn wrap_filled(self: &Rc<Self>, filled: Rc<FilledInner>) -> WorkerTable<P, I>;
    /// Wraps a `Population` in a `WorkerTable`.
    #[must_use = "discarding the table handle drops the assembled population"]
    fn wrap_population(self: &Rc<Self>, population: Population) -> WorkerTable<P, I>;
}

/// Inspect storage metadata.
pub(crate) trait TableSchema {
    /// Borrows the declared `Shape` of this table backing.
    fn shape(&self) -> &Shape;
}

/// Read cells and query lazily indexed rows.
pub(crate) trait TableLookup {
    /// Reads one cell from this table backing.
    fn cell_at(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
    /// Opens a `WorkerColumn` cursor for `column` on this table backing.
    fn column_at(&self, column: ColumnNumber) -> WorkerColumn<'_>;
    /// Looks up `key` in an owned table's lazily-built column index.
    fn owned_rows_of<'a>(
        &'a self,
        owned: &'a OwnedInner,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a>;
    /// Looks up `key` in a filled table's lazily-built column index (one-pass exact-size key iterator).
    fn filled_rows_of<'a>(
        &'a self,
        filled: &'a FilledInner,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a>;
    /// Materializes `pop` once and looks up `key` in its lazily-built whole-table index.
    fn materialized_rows_of<'a>(
        &'a self,
        pop: &'a Population,
        column: ColumnNumber,
        key: CellWord,
    ) -> MatchedRows<'a>;
}
