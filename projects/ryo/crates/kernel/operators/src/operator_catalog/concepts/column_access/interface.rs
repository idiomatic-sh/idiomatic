//! The `column_access` contract.

use super::schema::WholeColumns;
use crate::kernels::concepts::columns::schema::{
    BoundCursors, INLINE_COLUMNS, OpenedColumn, OpenedColumns,
};
use crate::kernels::concepts::flat_eval::schema::{INLINE_TABLE_CURSORS, TableCursors};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// Open and reuse cursors on the reader chosen for the current operation.
pub(crate) trait ColumnAccessServicePort: TableColumns + Sized {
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
    /// Bind every declared position once in caller order, deduplicating repeated column ordinals.
    fn bind_columns(&self, columns: &[ColumnNumber]) -> BoundCursors<Self::Cursor<'_>>;
    /// Open every physical column cursor into stack-inline storage when narrow.
    fn table_cursors(&self) -> Result<TableCursors<Self::Cursor<'_>>, OperatorFault>;
    /// Open the complete row in its original column order.
    fn all_columns(
        &self,
    ) -> Result<
        WholeColumns<impl ExactSizeIterator<Item = CellKind> + Clone, Self::Cursor<'_>>,
        OperatorFault,
    >;
    /// Check all addresses before reading any cell kind, retaining the first missing ordinal.
    fn require_spans<const N: usize>(
        &self,
        operands: [ColumnNumber; N],
    ) -> Result<(), OperatorFault>;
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
    fn bind_columns(&self, columns: &[ColumnNumber]) -> BoundCursors<Self::Cursor<'_>> {
        let Some((&first, rest)) = columns.split_first() else {
            return BoundCursors::Empty;
        };
        let mut opened = OpenedColumns::default();
        let mut open = |column| {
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
    fn table_cursors(&self) -> Result<TableCursors<Self::Cursor<'_>>, OperatorFault> {
        let width = usize::from(self.width());
        if width == 0_usize {
            return Ok(TableCursors::Empty);
        }
        let _last =
            u32::try_from(width - 1_usize).map_err(|_overflow| OperatorFault::ShapeMismatch)?;
        if width <= INLINE_TABLE_CURSORS {
            let first = self.column(ColumnNumber::from(0_u32));
            let mut slots = [first; INLINE_TABLE_CURSORS];
            for (idx, slot) in slots.iter_mut().enumerate().take(width).skip(1_usize) {
                *slot = self.column(ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)));
            }
            return Ok(TableCursors::Inline {
                slots,
                len: Count::from(width),
            });
        }
        let wide = (0..=u32::MAX)
            .take(width)
            .map(|ordinal| self.column(ordinal.into()))
            .collect::<Vec<<T as TableColumns>::Cursor<'_>>>();
        Ok(TableCursors::Wide(wide))
    }
    fn all_columns(
        &self,
    ) -> Result<
        WholeColumns<impl ExactSizeIterator<Item = CellKind> + Clone, Self::Cursor<'_>>,
        OperatorFault,
    > {
        let width = self.width();
        let _last = u32::try_from(usize::from(width).saturating_sub(1))
            .map_err(|_cause| OperatorFault::ShapeMismatch)?;
        Ok(WholeColumns {
            kinds: (0..usize::from(width))
                .map(move |at| self.kind(u32::try_from(at).unwrap_or(u32::MAX).into())),
            cursors: (0..=u32::MAX)
                .take(usize::from(width))
                .map(|ordinal| self.column(ordinal.into()))
                .collect::<Vec<<T as TableColumns>::Cursor<'_>>>(),
        })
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
}
