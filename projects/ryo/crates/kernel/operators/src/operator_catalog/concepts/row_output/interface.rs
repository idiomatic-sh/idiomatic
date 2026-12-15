//! Emit projected rows through the sink owned by the current step.
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    table::{
        schema::ColumnNumber,
        types::{CellKind, CellWord, Count, RowNumber},
    },
};

/// Emit projected rows through the sink owned by the current step.
pub(crate) trait RowOutputServicePort: RowWriteServicePort {
    /// A writer can obtain each output value directly from its source without a separately owned row.
    fn append_row(
        &mut self,
        width: Count,
        kind: impl Fn(ColumnNumber) -> CellKind,
        value: impl Fn(ColumnNumber) -> CellWord,
    );
    /// Write one partitioned result directly from its representative input row.
    fn emit_partitioned<C>(
        &mut self,
        columns: &GraphColumns<C>,
        kinds: &[CellKind],
        first: RowNumber,
        origin: CellWord,
        destination: CellWord,
    ) where
        C: ColumnRead;
}
