//! Write rows projected from source columns without an owned row buffer.
use ryo_table::{CellKind, CellWord, ColumnNumber, ColumnRead, Count, RowNumber, StoredRead};

/// Write rows projected from source columns without an owned row buffer.
pub(crate) trait WriteProjection {
    /// A writer can obtain each output value directly from its source without a separately owned row.
    fn append_row(
        &mut self,
        width: Count,
        kind: impl Fn(ColumnNumber) -> CellKind,
        value: impl Fn(ColumnNumber) -> CellWord,
    );
    /// Forward an original row directly to the store, including its zero-column multiplicity.
    fn selected(&mut self, source: &impl StoredRead, columns: &[impl ColumnRead], row: RowNumber);
    /// Append one computed field to a borrowed source row without materializing its prefix.
    fn with_field(
        &mut self,
        source: &impl StoredRead,
        columns: &[impl ColumnRead],
        at: RowNumber,
        field: CellKind,
        word: CellWord,
    );
    /// Lend the source prefix and produce each additional field only when the store reads it.
    fn with_fields(
        &mut self,
        source: &impl StoredRead,
        columns: &[impl ColumnRead],
        at: RowNumber,
        suffix: Count,
        kind: impl Fn(Count) -> CellKind,
        value: impl Fn(Count) -> CellWord,
    );
}
