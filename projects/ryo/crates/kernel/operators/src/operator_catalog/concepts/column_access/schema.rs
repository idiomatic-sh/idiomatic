//! Cursors and the lazy schema stream are opened together in ordinal order.
use crate::operator_catalog::concepts::row_write::schema::{
    InternalRow, JoinedFields, ProjectedRow,
};
use core::ops::Deref;
use core::ops::DerefMut;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use std::iter::{self, Once};
use std::slice::Iter;
use std::vec::IntoIter as VecIntoIter;

/// Ordered column cursors opened together for one table scan.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ColumnCursors<C>(pub(crate) Vec<C>);

impl<C> Deref for ColumnCursors<C> {
    type Target = Vec<C>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<C> DerefMut for ColumnCursors<C> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<C> From<Vec<C>> for ColumnCursors<C> {
    fn from(value: Vec<C>) -> Self {
        Self(value)
    }
}

impl<C> From<ColumnCursors<C>> for Vec<C> {
    fn from(value: ColumnCursors<C>) -> Self {
        value.0
    }
}

impl<C> AsRef<[C]> for ColumnCursors<C> {
    fn as_ref(&self) -> &[C] {
        &self.0
    }
}

impl<C> IntoIterator for ColumnCursors<C> {
    type Item = C;
    type IntoIter = VecIntoIter<C>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, C> IntoIterator for &'a ColumnCursors<C> {
    type Item = &'a C;
    type IntoIter = Iter<'a, C>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<C> FromIterator<C> for ColumnCursors<C> {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = C>,
    {
        Self(iter.into_iter().collect())
    }
}

/// Only column access can produce a complete view. A key subset is never a whole row.
pub(crate) struct WholeColumns<K, C> {
    /// Restartable ordinal stream. Opening the columns never reads the schema eagerly.
    pub(super) kinds: K,
    /// Borrowed cursor handles without copies of table cells.
    pub(super) cursors: Vec<C>,
}
impl<K, C> AsRef<[C]> for WholeColumns<K, C> {
    fn as_ref(&self) -> &[C] {
        &self.cursors
    }
}
impl<K, C> From<WholeColumns<K, C>> for Vec<C> {
    fn from(columns: WholeColumns<K, C>) -> Self {
        columns.cursors
    }
}

/// Walk one value per opened column without copying a row into scratch.
pub(crate) struct RowCells<'a, C> {
    /// Remaining columns in ordinal order.
    cursors: Iter<'a, C>,
    /// Row common to every cursor.
    row: RowNumber,
}
impl<C: ColumnReadServicePort> Iterator for RowCells<'_, C> {
    type Item = CellWord;
    fn next(&mut self) -> Option<CellWord> {
        self.cursors.next().map(|cursor| cursor.at(self.row))
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.cursors.size_hint()
    }
}
impl<C: ColumnReadServicePort> ExactSizeIterator for RowCells<'_, C> {}

impl<'a, K: ExactSizeIterator<Item = CellKind> + Clone, C: ColumnReadServicePort>
    From<(&'a WholeColumns<K, C>, RowNumber)> for InternalRow<K, RowCells<'a, C>>
{
    fn from((columns, row): (&'a WholeColumns<K, C>, RowNumber)) -> Self {
        Self(ProjectedRow {
            kinds: columns.kinds.clone(),
            values: RowCells {
                cursors: columns.cursors.iter(),
                row,
            },
        })
    }
}
impl<'a, K: ExactSizeIterator<Item = CellKind> + Clone, C: ColumnReadServicePort>
    From<(&'a WholeColumns<K, C>, RowNumber, CellKind, CellWord)>
    for InternalRow<JoinedFields<K, Once<CellKind>>, JoinedFields<RowCells<'a, C>, Once<CellWord>>>
{
    fn from(
        (columns, row, kind, value): (&'a WholeColumns<K, C>, RowNumber, CellKind, CellWord),
    ) -> Self {
        Self::from((
            InternalRow::from((columns, row)).0,
            ProjectedRow {
                kinds: iter::once(kind),
                values: iter::once(value),
            },
        ))
    }
}
