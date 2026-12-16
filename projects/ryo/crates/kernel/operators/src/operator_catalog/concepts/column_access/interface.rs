//! The `column_access` contract.

use crate::kernels::concepts::columns::schema::{BoundCursors, OpenedColumns};
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, RowCount, RowNumber};

/// Open and reuse cursors on the reader chosen for the current operation.
pub(crate) trait ColumnAccessServicePort {
    /// Cursors belong to the original reader.
    type Cursor: ColumnReadServicePort;
    /// Stream each stored column in ordinal order, opening cursors only on demand.
    fn batches(&self) -> impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>;
    /// Stream the requested cells in caller order, including repetitions.
    fn gathered(
        &self,
        rows: &[RowNumber],
        columns: &[ColumnNumber],
    ) -> impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>;

    /// Open each requested column once; kernels keep the cursors through their complete scan.
    fn cursors(&self, ordinals: &[ColumnNumber]) -> Vec<Self::Cursor>;
    /// Return the already-opened cursor for `column`, or open and record it once.
    fn open_column(
        &self,
        opened: &mut OpenedColumns<Self::Cursor>,
        column: ColumnNumber,
    ) -> Self::Cursor;
    /// Bind every declared position once in caller order, reusing any previously opened column.
    fn bind_columns(
        &self,
        opened: &mut OpenedColumns<Self::Cursor>,
        columns: &[ColumnNumber],
    ) -> BoundCursors<Self::Cursor>;
    /// Open the complete row in its original column order.
    fn all_columns(&self) -> Result<Vec<Self::Cursor>, OperatorFault>;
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
        cursors: &[Self::Cursor],
        digest: Option<CellWord>,
        count: RowCount,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    >;
    /// Forward an original row directly to the store, including its zero-column multiplicity.
    fn selected(
        &self,
        columns: &[Self::Cursor],
        row: RowNumber,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    >;
    /// Append one computed field to a borrowed source row without materializing its prefix.
    fn with_field(
        &self,
        columns: &[Self::Cursor],
        at: RowNumber,
        field: CellKind,
        word: CellWord,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    >;
    /// Lend the source prefix and produce each additional field only when the store reads it.
    fn with_fields(
        &self,
        columns: &[Self::Cursor],
        at: RowNumber,
        suffix: ProjectedRow<
            impl ExactSizeIterator<Item = CellKind>,
            impl ExactSizeIterator<Item = CellWord>,
        >,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    >;
}
