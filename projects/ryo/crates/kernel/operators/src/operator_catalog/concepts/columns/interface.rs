//! Logical column resolution, cursor binding and row output contracts.
use crate::kernels::concepts::columns::schema::BoundCursors;
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, ColumnRead, Count, RowNumber, Shape, ShapeColumn,
    StoredRead, TableColumns,
};

/// Select and append complete rows without allocating a row buffer.
pub(crate) trait FilteredRows {
    /// Visit all addressable source rows in order, appending only hits.
    fn copy_matching(
        &self,
        source: &impl StoredRead,
        columns: &[impl ColumnRead],
        writer: &mut impl RowWrite,
        keep: impl FnMut(RowNumber) -> ryo_table::RowHit,
    ) -> Result<(), OperatorFault>;
}

/// Write rows or gathered/appended batches without taking ownership of column cell vectors.
pub(crate) trait RowWrite {
    /// Append one row of cells.
    fn row(&mut self, cells: &[CellWord]);

    /// Gather selected rows and columns from `from`.
    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]);

    /// Append every row from `from`.
    fn append(&mut self, from: &impl TableColumns);
}

impl<W> RowWrite for W
where
    W: ryo_table::TableWrite,
{
    #[inline]
    fn row(&mut self, cells: &[CellWord]) {
        ryo_table::TableWrite::row(self, cells);
    }

    #[inline]
    fn gather(&mut self, from: &impl TableColumns, rows: &[RowNumber], columns: &[ColumnNumber]) {
        ryo_table::TableWrite::gather(self, from, rows, columns);
    }

    #[inline]
    fn append(&mut self, from: &impl TableColumns) {
        ryo_table::TableWrite::append(self, from);
    }
}

/// Read primary and paired schemas in authored input order.
pub(crate) trait InputShapes<'a> {
    /// Read the primary input without manufacturing a schema for an unbound call.
    fn primary(&self) -> Result<&'a Shape, OperatorFault>;
    /// Resolve the requested output from exactly the specified side.
    fn sided(&self, output: &[OutputColumn]) -> Result<Shape, OperatorFault>;
}

/// Resolve a step reference before reading its source.
pub(crate) trait StepLookup {
    /// Resolve a named step against its original written input ordering.
    fn by_step<'a>(
        &self,
        shapes: &[&'a Shape],
        step: StepNumber,
    ) -> Result<&'a Shape, OperatorFault>;
    /// Find the authored input position of a referenced step.
    fn step_position(&self, step: StepNumber) -> Result<SourceOrdinal, OperatorFault>;
}

/// Look up columns and construct projections on a logical schema.
pub(crate) trait ShapeColumns {
    /// Look up a column by its spelling, preserving the first duplicate and error payload.
    fn named(&self, name: &ColumnName) -> Result<&ShapeColumn, OperatorFault>;
    /// Copy only the names and kinds requested by the projection.
    fn pick(&self, names: &[ColumnName]) -> Result<Vec<ShapeColumn>, OperatorFault>;
    /// Retain input columns in order before adding synthesized columns.
    fn append_fields(&self, extra: impl IntoIterator<Item = ShapeColumn>) -> Shape;
    /// Resolve a named column against its input schema.
    fn ordinal(&self, name: &ColumnName) -> Result<ColumnNumber, OperatorFault>;
    /// Look up a borrowed column spelling, owning it only when returning the missing-name diagnostic.
    fn borrowed_ordinal(
        &self,
        name: ryo_table::NameText<'_>,
    ) -> Result<ColumnNumber, OperatorFault>;
    /// Resolve named columns in the order specified by the call.
    fn ordinals(&self, names: &[ColumnName]) -> Result<Vec<ColumnNumber>, OperatorFault>;
}

/// Pair a planned name with a resolved physical kind.
pub(crate) trait ColumnField {
    /// Attach a planned column name to its resolved kind.
    fn field(&self, kind: CellKind) -> ShapeColumn;
}

/// Validate operand addresses and span kinds before a scan.
pub(crate) trait SpanOperands {
    /// Check all addresses before reading any cell kind, retaining the first missing ordinal.
    fn require_spans<const N: usize>(
        &self,
        operands: [ColumnNumber; N],
    ) -> Result<(), OperatorFault>;
}

/// Decode the low half of a physical cell.
pub(crate) trait CellOrdinal {
    /// Build 139's words, prefixes and syntax renderer decode their symbol or node ID
    /// from the low half of the table cell, including when its upper half is populated.
    fn low_ordinal<T>(self) -> T
    where
        T: From<u32>;
}

/// Enumerate the addressable rows of a relation.
pub(crate) trait RowNumbers {
    /// Address every readable row, including the maximal 32-bit ordinal.
    fn row_numbers(self) -> Result<impl Iterator<Item = RowNumber>, OperatorFault>;
}

/// Open a set of cursors for one physical input.
pub(crate) trait ReadColumns: TableColumns + Sized {
    /// Start a private cache bound to this reader.
    fn opened_columns(&self) -> impl ColumnCache<Self::Cursor<'_>>;
    /// Open each requested column once; kernels keep the cursors through their complete scan.
    fn cursors(&self, ordinals: &[ColumnNumber]) -> Vec<Self::Cursor<'_>>;
    /// Open the complete row in its original column order.
    fn all_columns(&self) -> Result<Vec<Self::Cursor<'_>>, OperatorFault>;
}

/// Reuse the first cursor opened at each ordinal of one input.
pub(crate) trait ColumnCache<C> {
    /// Return the already-opened cursor for `column`, or open and record it once.
    fn open_column(&mut self, column: ColumnNumber) -> C;
    /// Bind every declared position once in caller order, reusing any previously opened column.
    fn bind_columns(&mut self, columns: &[ColumnNumber]) -> BoundCursors<C>;
}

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

/// Group rows by the values of a partition key.
pub(crate) trait PartitionIndex {
    /// Clear the former file while retaining the reusable bucket allocation.
    fn clear_partitions(&mut self);
    /// Resolve collisions by rereading both rows through the declared partition columns.
    fn enter_partition(&mut self, columns: &[impl ColumnRead], row: RowNumber) -> RowNumber;
    /// Read an externally supplied seed without manufacturing an owned key for it.
    fn lookup_partition(
        &self,
        columns: &[impl ColumnRead],
        values: &[CellWord],
    ) -> Option<RowNumber>;
}

/// Write endpoints prefixed with their partition keys.
pub(crate) trait PartitionOutput {
    /// Write one partitioned result directly from its representative input row.
    fn emit_partitioned(
        &self,
        writer: &mut impl RowWrite,
        kinds: &[CellKind],
        first: RowNumber,
        origin: CellWord,
        destination: CellWord,
    );
}
