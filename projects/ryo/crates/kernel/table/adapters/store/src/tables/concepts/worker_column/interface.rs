//! Operations for worker column.
use super::types::WordTranslation;
use super::types::{ColumnCache, ColumnCursor};
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, RowNumber};

/// Read and lazily translate borrowed provider data.
pub trait WorkerColumnServicePort {
    /// Read-only cursor backed by the selected column representation.
    type Cursor<'c>: ColumnReadServicePort + From<ColumnCursor<'c>> + Copy;
    /// Reserve one lazy translation cache slot per column.
    fn new_cache(&self, width: Count) -> ColumnCache;
    /// Release any per-column read-ask counters tracked for `cache`.
    fn release_cache(&self, cache: &ColumnCache);
    /// Read one cell, installing a translation cache on repeated probes.
    fn lent_cell(
        &self,
        cache: &ColumnCache,
        column: ColumnNumber,
        row: RowNumber,
        slice: &[CellWord],
        kind: CellKind,
        words: WordTranslation<'_>,
    ) -> CellWord;
    /// Open a cursor over an original or translated column.
    fn lent_column<'c>(
        &self,
        cache: &'c ColumnCache,
        column: ColumnNumber,
        slice: &'c [CellWord],
        kind: CellKind,
        words: WordTranslation<'c>,
    ) -> Self::Cursor<'c>;
}
