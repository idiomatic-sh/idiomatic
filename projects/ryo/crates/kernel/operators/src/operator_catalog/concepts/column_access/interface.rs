//! Open and reuse cursors on the reader chosen for the current operation.
use crate::kernels::concepts::columns::schema::{BoundCursors, OpenedColumns};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Open and reuse cursors on the reader chosen for the current operation.
pub(crate) trait ColumnAccessServicePort: TableColumnsServicePort {
    /// Open each requested column once; kernels keep the cursors through their complete scan.
    fn cursors(&self, ordinals: &[ColumnNumber]) -> Vec<Self::Cursor<'_>>;
    /// Return the already-opened cursor for `column`, or open and record it once.
    fn open_column<'a>(
        &'a self,
        opened: &mut OpenedColumns<Self::Cursor<'a>>,
        column: ColumnNumber,
    ) -> Self::Cursor<'a>;
    /// Bind every declared position once in caller order, reusing any previously opened column.
    fn bind_columns<'a>(
        &'a self,
        opened: &mut OpenedColumns<Self::Cursor<'a>>,
        columns: &[ColumnNumber],
    ) -> BoundCursors<Self::Cursor<'a>>;
    /// Open the complete row in its original column order.
    fn all_columns(&self) -> Result<Vec<Self::Cursor<'_>>, OperatorFault>;
    /// Check all addresses before reading any cell kind, retaining the first missing ordinal.
    fn require_spans<const N: usize>(
        &self,
        operands: [ColumnNumber; N],
    ) -> Result<(), OperatorFault>;
    /// Publish a group's first key row followed by the optional digest and the signed count.
    fn with_count(
        &self,
        first: RowNumber,
        keys: &[ColumnNumber],
        cursors: &[Self::Cursor<'_>],
        digest: Option<CellWord>,
        count: ryo_table::table::types::RowCount,
    ) -> impl TableColumnsServicePort;
    /// Forward an original row directly to the store, including its zero-column multiplicity.
    fn selected(
        &self,
        columns: &[Self::Cursor<'_>],
        row: RowNumber,
    ) -> impl TableColumnsServicePort;
    /// Append one computed field to a borrowed source row without materializing its prefix.
    fn with_field(
        &self,
        columns: &[Self::Cursor<'_>],
        at: RowNumber,
        field: CellKind,
        word: CellWord,
    ) -> impl TableColumnsServicePort;
    /// Lend the source prefix and produce each additional field only when the store reads it.
    fn with_fields(
        &self,
        columns: &[Self::Cursor<'_>],
        at: RowNumber,
        suffix: Count,
        kind: impl Fn(Count) -> CellKind,
        value: impl Fn(Count) -> CellWord,
    ) -> impl TableColumnsServicePort;
}
