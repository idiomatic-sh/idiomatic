//! The `table_read` contract.

use crate::row_lookup::types::ColumnLookup;
use crate::table::schema::ColumnNumber;
use crate::table::types::CellWord;
use crate::table::types::IndexState;
use crate::table::types::MatchedRows;
use crate::table::types::RowNumber;
use crate::table_columns::interface::TableColumnsServicePort;
/// Adds keyed row lookup in the bound table's namespace.
pub trait TableReadServicePort: TableColumnsServicePort {
    /// Replaces what `into` holds with the rows whose cell in `column` is `key`, in row order: a population's
    /// whole-key read over its pieces (build 139's `matching_rows`, which clears first, population.rs:449-460).
    fn matching(&self, column: ColumnNumber, key: CellWord, into: &mut Vec<RowNumber>);
    /// The rows the table's own index holds for the key, borrowed (build 139's `Index::get`, finish.rs:3901-3911); a
    /// table with no index of its column builds it on the first ask, as `table_index` does. Per key; copies nothing.
    fn rows_of(&self, column: ColumnNumber, key: CellWord) -> MatchedRows<'_>;
    /// Lazily yield matches in row order, stopping as soon as the caller drops the iterator.
    fn find(&self, column: ColumnNumber, key: CellWord) -> impl Iterator<Item = RowNumber> + '_;
    /// Reports whether `column` already holds a built lookup index without constructing one.
    fn index_state(&self, _column: ColumnNumber) -> IndexState {
        IndexState::Unindexed
    }
    /// Pre-resolve and borrow a single-table column postings view once before a probe loop.
    fn column_lookup(&self, _column: ColumnNumber) -> ColumnLookup<'_> {
        ColumnLookup::Unavailable
    }
}
