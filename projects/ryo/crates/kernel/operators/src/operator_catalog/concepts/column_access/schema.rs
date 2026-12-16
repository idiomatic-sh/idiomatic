//! Cursors and the lazy schema stream are opened together in ordinal order.
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};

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
impl<K: ExactSizeIterator<Item = CellKind> + Clone, C: ColumnReadServicePort> WholeColumns<K, C> {
    /// Borrow the cells at one row with the schema that opened these cursors.
    pub(crate) fn selected(
        &self,
        row: RowNumber,
    ) -> ProjectedRow<K, impl ExactSizeIterator<Item = CellWord>> {
        ProjectedRow {
            kinds: self.kinds.clone(),
            values: self.cursors.iter().map(move |cursor| cursor.at(row)),
        }
    }
}
