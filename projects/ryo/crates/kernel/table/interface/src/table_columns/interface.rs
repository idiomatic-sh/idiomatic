//! The `table_columns` contract.

use crate::column_read::interface::ColumnReadServicePort;
use crate::stored_read::interface::StoredReadServicePort;
use crate::table::schema::ColumnNumber;
/// Opens borrowed column cursors for positional reads of a worker table or a provider fill.
pub trait TableColumnsServicePort: StoredReadServicePort {
    /// Borrows one column for repeated reads.
    type Cursor<'c>: ColumnReadServicePort
    where
        Self: 'c;
    /// Opens a cursor once for this column.
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_>;
}
