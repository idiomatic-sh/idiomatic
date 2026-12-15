//! Borrow the selected physical column sink only when a projection emits cells.
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use ryo_table::table_fill::interface::TableFillServicePort;

/// Column storage and scalar rows belong to the same projection.
pub(crate) trait ProjectionWriterServicePort: RowWriteServicePort {
    /// Lend one batch of column operations without reopening the writer per column.
    fn projection(&mut self) -> &mut impl TableFillServicePort;
}
