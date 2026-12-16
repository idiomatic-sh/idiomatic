//! The `column_access` service.

use super::interface::ColumnAccessServicePort;
use crate::kernels::concepts::columns::schema::{
    BoundCursors, INLINE_COLUMNS, OpenedColumn, OpenedColumns,
};
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::AggregateCount;
use core::ops::Index;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// Reject any physical column that could not be addressed by a `ColumnNumber`.
fn check_width(width: Count) -> Result<(), OperatorFault> {
    u32::try_from(usize::from(width).saturating_sub(1))
        .map(|_| ())
        .map_err(|_cause| OperatorFault::ShapeMismatch)
}

/// Borrow a caller-selected table without opening any columns at binding time.
pub(super) struct ColumnAccessService<'scan, T> {
    /// Reader whose cursor lifetime is independent of this view.
    reader: &'scan T,
}
impl<'scan, T: TableColumns> ColumnAccessService<'scan, T> {
    /// Bind the selected provider.
    pub(super) const fn new(reader: &'scan T) -> Self {
        Self { reader }
    }
}
impl<'scan, T: TableColumns> ColumnAccessServicePort for ColumnAccessService<'scan, T> {
    type Cursor = T::Cursor<'scan>;
    fn batches(&self) -> impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>> {
        let count = self.reader.rows();
        (0..usize::from(self.reader.width())).map(move |index| {
            let cursor = self
                .reader
                .column(u32::try_from(index).unwrap_or(u32::MAX).into());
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
            let cursor = self.reader.column(ordinal);
            rows.iter().copied().map(move |row| cursor.at(row))
        })
    }
    fn cursors(&self, ordinals: &[ColumnNumber]) -> Vec<Self::Cursor> {
        ordinals
            .iter()
            .map(|ordinal| self.reader.column(*ordinal))
            .collect::<Vec<<T as TableColumns>::Cursor<'_>>>()
    }
    fn open_column(
        &self,
        opened: &mut OpenedColumns<Self::Cursor>,
        column: ColumnNumber,
    ) -> Self::Cursor {
        let used = usize::from(opened.len);
        for entry in opened.inline.iter().take(used).flatten() {
            if entry.column == column {
                return entry.cursor;
            }
        }
        if let Some(entry) = opened.overflow.iter().find(|entry| entry.column == column) {
            return entry.cursor;
        }
        let cursor = self.reader.column(column);
        let entry = OpenedColumn { column, cursor };
        if let Some(slot) = opened.inline.get_mut(used) {
            *slot = Some(entry);
            opened.len = (used + 1).into();
        } else {
            opened.overflow.push(entry);
        }
        cursor
    }
    fn bind_columns(
        &self,
        opened: &mut OpenedColumns<Self::Cursor>,
        columns: &[ColumnNumber],
    ) -> BoundCursors<Self::Cursor> {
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
    fn all_columns(&self) -> Result<Vec<Self::Cursor>, OperatorFault> {
        let width = self.reader.width();
        check_width(width)?;
        Ok((0..=u32::MAX)
            .take(usize::from(width))
            .map(|ordinal| self.reader.column(ordinal.into()))
            .collect::<Vec<<T as TableColumns>::Cursor<'_>>>())
    }
    fn require_spans<const N: usize>(
        &self,
        operands: [ColumnNumber; N],
    ) -> Result<(), OperatorFault> {
        let width = usize::from(self.reader.width());
        for index in operands {
            if usize::try_from(u32::from(index)).unwrap_or(usize::MAX) >= width {
                return Err(OperatorFault::NoSuchColumn { index });
            }
        }
        if operands
            .iter()
            .any(|&index| self.reader.kind(index) != CellKind::Span)
        {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(())
    }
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
    > {
        debug_assert_eq!(keys.len(), cursors.len(), "one cursor per group key");
        let count = CellWord::from(AggregateCount(count));
        let fields = 0..keys.len() + 1 + usize::from(digest.is_some());
        ProjectedRow {
            kinds: fields.clone().map(move |at| {
                keys.get(at)
                    .map_or(CellKind::Number, |&column| self.reader.kind(column))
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
        columns: &[Self::Cursor],
        row: RowNumber,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    > {
        let fields = 0..usize::from(self.reader.width());
        ProjectedRow {
            kinds: fields.clone().map(move |at| {
                self.reader
                    .kind(u32::try_from(at).unwrap_or(u32::MAX).into())
            }),
            values: fields.map(move |at| Index::index(columns, at).at(row)),
        }
    }
    fn with_field(
        &self,
        columns: &[Self::Cursor],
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
        columns: &[Self::Cursor],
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
