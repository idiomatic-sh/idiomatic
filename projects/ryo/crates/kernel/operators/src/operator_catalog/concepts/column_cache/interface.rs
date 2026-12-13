//! Reuse the first cursor opened at each ordinal of one input.
use crate::kernels::concepts::columns::schema::BoundCursors;
use ryo_table::{ColumnNumber, TableColumns};

/// Reuse the first cursor opened at each ordinal of one input.
pub(crate) trait ColumnCache<C> {
    /// Table that owns all the cursors in this binding.
    type Reader: TableColumns;
    /// Read the kind or row count from the same physical source.
    fn reader(&self) -> &Self::Reader;

    /// Return the already-opened cursor for `column`, or open and record it once.
    fn open_column(&mut self, column: ColumnNumber) -> C;
    /// Bind every declared position once in caller order, reusing any previously opened column.
    fn bind_columns(&mut self, columns: &[ColumnNumber]) -> BoundCursors<C>;
}
