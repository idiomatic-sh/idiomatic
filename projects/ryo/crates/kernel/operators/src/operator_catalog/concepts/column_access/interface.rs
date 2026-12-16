//! The `column_access` contract.

use super::schema::WholeColumns;
use crate::kernels::concepts::columns::schema::{
    BoundCursors, INLINE_COLUMNS, OpenedColumn, OpenedColumns,
};
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::AggregateCount;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// Open and reuse cursors on the reader chosen for the current operation.
pub(crate) trait ColumnAccessServicePort: TableColumns {
    /// Stream each stored column in ordinal order, opening cursors only on demand.
    fn batches(&self) -> impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>;
    /// Stream the requested cells in caller order, including repetitions.
    fn gathered(
        &self,
        rows: &[RowNumber],
        columns: &[ColumnNumber],
    ) -> impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>;

    /// Open each requested column once; kernels keep the cursors through their complete scan.
    fn cursors(&self, ordinals: &[ColumnNumber]) -> Vec<Self::Cursor<'_>>;
    /// Return the already-opened cursor for `column`, or open and record it once.
    fn open_column<'scan>(
        &'scan self,
        opened: &mut OpenedColumns<Self::Cursor<'scan>>,
        column: ColumnNumber,
    ) -> Self::Cursor<'scan>;
    /// Bind every declared position once in caller order, reusing any previously opened column.
    fn bind_columns<'scan>(
        &'scan self,
        opened: &mut OpenedColumns<Self::Cursor<'scan>>,
        columns: &[ColumnNumber],
    ) -> BoundCursors<Self::Cursor<'scan>>;
    /// Open the complete row in its original column order.
    fn all_columns(&self) -> Result<WholeColumns<Self::Cursor<'_>>, OperatorFault>;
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
        count: RowCount,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    >;
    /// Forward an original row directly to the store, including its zero-column multiplicity.
    fn selected(
        &self,
        columns: &WholeColumns<Self::Cursor<'_>>,
        row: RowNumber,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    >;
    /// Append one computed field to a borrowed source row without materializing its prefix.
    fn with_field(
        &self,
        columns: &WholeColumns<Self::Cursor<'_>>,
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
        columns: &WholeColumns<Self::Cursor<'_>>,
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

// Projection borrows the caller's table. This extension never chooses a reader,
// a writer, or a recorder, and has no separate state to construct.
impl<T: TableColumns> ColumnAccessServicePort for T {
    fn batches(&self) -> impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>> {
        let count = self.rows();
        (0..usize::from(self.width())).map(move |index| {
            let cursor = self.column(u32::try_from(index).unwrap_or(u32::MAX).into());
            (0..=u32::MAX)
                .take(usize::from(count))
                .map(move |row| cursor.at(row.into()))
        })
    }
    fn gathered(
        &self,
        rows: &[RowNumber],
        columns: &[ColumnNumber],
    ) -> impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>> {
        columns.iter().map(move |&ordinal| {
            let cursor = self.column(ordinal);
            rows.iter().copied().map(move |row| cursor.at(row))
        })
    }
    fn cursors(&self, ordinals: &[ColumnNumber]) -> Vec<Self::Cursor<'_>> {
        ordinals
            .iter()
            .map(|ordinal| self.column(*ordinal))
            .collect::<Vec<<T as TableColumns>::Cursor<'_>>>()
    }
    fn open_column<'scan>(
        &'scan self,
        opened: &mut OpenedColumns<Self::Cursor<'scan>>,
        column: ColumnNumber,
    ) -> Self::Cursor<'scan> {
        let used = usize::from(opened.len);
        for entry in opened.inline.iter().take(used).flatten() {
            if entry.column == column {
                return entry.cursor;
            }
        }
        if let Some(entry) = opened.overflow.iter().find(|entry| entry.column == column) {
            return entry.cursor;
        }
        let cursor = self.column(column);
        let entry = OpenedColumn { column, cursor };
        if let Some(slot) = opened.inline.get_mut(used) {
            *slot = Some(entry);
            opened.len = (used + 1).into();
        } else {
            opened.overflow.push(entry);
        }
        cursor
    }
    fn bind_columns<'scan>(
        &'scan self,
        opened: &mut OpenedColumns<Self::Cursor<'scan>>,
        columns: &[ColumnNumber],
    ) -> BoundCursors<Self::Cursor<'scan>> {
        let mut open = |column| self.open_column(opened, column);
        let Some((&first, rest)) = columns.split_first() else {
            return BoundCursors::Empty;
        };
        if columns.len() > INLINE_COLUMNS {
            return BoundCursors::Wide(columns.iter().copied().map(open).collect());
        }
        let mut slots = [open(first); INLINE_COLUMNS];
        for (slot, &column) in slots.iter_mut().skip(1).zip(rest) {
            *slot = open(column);
        }
        BoundCursors::Short {
            slots,
            width: columns.len().into(),
        }
    }
    fn all_columns(&self) -> Result<WholeColumns<Self::Cursor<'_>>, OperatorFault> {
        let width = self.width();
        let _last = u32::try_from(usize::from(width).saturating_sub(1))
            .map_err(|_cause| OperatorFault::ShapeMismatch)?;
        Ok(WholeColumns(
            (0..=u32::MAX)
                .take(usize::from(width))
                .map(|ordinal| self.column(ordinal.into()))
                .collect::<Vec<<T as TableColumns>::Cursor<'_>>>(),
        ))
    }
    fn require_spans<const N: usize>(
        &self,
        operands: [ColumnNumber; N],
    ) -> Result<(), OperatorFault> {
        let width = usize::from(self.width());
        for index in operands {
            if usize::try_from(u32::from(index)).unwrap_or(usize::MAX) >= width {
                return Err(OperatorFault::NoSuchColumn { index });
            }
        }
        if operands
            .iter()
            .any(|&index| self.kind(index) != CellKind::Span)
        {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(())
    }
    fn with_count(
        &self,
        first: RowNumber,
        keys: &[ColumnNumber],
        cursors: &[Self::Cursor<'_>],
        digest: Option<CellWord>,
        count: RowCount,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    > {
        debug_assert_eq!(keys.len(), cursors.len(), "one cursor per group key");
        let count = CellWord::from(AggregateCount(count));
        let fields = 0..keys.len() + 1 + usize::from(digest.is_some());
        ProjectedRow {
            kinds: fields.clone().map(move |at| {
                keys.get(at)
                    .map_or(CellKind::Number, |&column| self.kind(column))
            }),
            values: fields.map(move |at| match cursors.get(at) {
                Some(column) => column.at(first),
                None if at == keys.len() => digest.unwrap_or(count),
                None => count,
            }),
        }
    }
    fn selected(
        &self,
        columns: &WholeColumns<Self::Cursor<'_>>,
        row: RowNumber,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    > {
        let cursors = columns.as_ref();
        debug_assert_eq!(
            usize::from(self.width()),
            cursors.len(),
            "one cursor per source field"
        );
        ProjectedRow {
            kinds: (0..cursors.len())
                .map(move |at| self.kind(u32::try_from(at).unwrap_or(u32::MAX).into())),
            values: cursors.iter().map(move |column| column.at(row)),
        }
    }
    fn with_field(
        &self,
        columns: &WholeColumns<Self::Cursor<'_>>,
        at: RowNumber,
        field: CellKind,
        word: CellWord,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    > {
        self.with_fields(
            columns,
            at,
            ProjectedRow {
                kinds: std::iter::once(field),
                values: std::iter::once(word),
            },
        )
    }
    fn with_fields(
        &self,
        columns: &WholeColumns<Self::Cursor<'_>>,
        at: RowNumber,
        suffix: ProjectedRow<
            impl ExactSizeIterator<Item = CellKind>,
            impl ExactSizeIterator<Item = CellWord>,
        >,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    > {
        let prefix = self.selected(columns, at);
        debug_assert_eq!(
            suffix.kinds.len(),
            suffix.values.len(),
            "one kind per projected field"
        );
        let width = prefix.values.len() + suffix.values.len();
        let mut kinds = prefix.kinds.chain(suffix.kinds);
        let mut values = prefix.values.chain(suffix.values);
        ProjectedRow {
            kinds: std::iter::repeat_n((), width)
                .map(move |()| kinds.next().unwrap_or(CellKind::Number)),
            values: std::iter::repeat_n((), width).map(move |()| values.next().unwrap_or_default()),
        }
    }
}
