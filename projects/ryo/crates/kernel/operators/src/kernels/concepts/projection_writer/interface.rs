//! Borrow the selected physical column sink only when a projection emits cells.
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use ryo_table::table_fill::interface::TableFillServicePort;

/// Column storage and scalar rows belong to the same projection.
pub trait ProjectionWriterServicePort: RowWriteServicePort {
    /// Physical sink selected for every batch in this projection.
    type Sink: TableFillServicePort;
    /// Lend one batch of column operations without reopening the writer per column.
    fn projection(&mut self) -> &mut Self::Sink;
}
