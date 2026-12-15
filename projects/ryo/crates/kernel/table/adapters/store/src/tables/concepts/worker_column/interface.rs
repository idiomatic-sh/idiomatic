//! Operations for worker column.
use super::types::{ColumnCache, ColumnCursor};

use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::WordMap;

/// Read and lazily translate borrowed provider data.
pub(crate) trait WorkerColumnServicePort {
    /// Read-only cursor backed by the selected column representation.
    type Cursor<'c>: ryo_table::column_read::interface::ColumnReadServicePort
        + From<ColumnCursor<'c>>
        + Copy;
    /// Read one cell, installing a translation cache on repeated probes.
    fn lent_cell(
        &self,
        cache: &ColumnCache,
        column: ColumnNumber,
        row: RowNumber,
        slice: &[CellWord],
        kind: CellKind,
        words: Option<&WordMap>,
    ) -> CellWord;
    /// Open a cursor over an original or translated column.
    fn lent_column<'c>(
        &self,
        cache: &'c ColumnCache,
        column: ColumnNumber,
        slice: &'c [CellWord],
        kind: CellKind,
        words: Option<&'c WordMap>,
    ) -> Self::Cursor<'c>;
}
