//! The schema and its full set of opened cursors belong to the same source.
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Only column access constructs this view. Key subsets cannot stand in for full rows.
pub(crate) struct WholeColumns<'scan, T: TableColumnsServicePort> {
    /// Supplies kinds in the same ordinal order as the opened columns.
    pub(super) source: &'scan T,
    /// No cell data is copied.
    pub(super) cursors: Vec<T::Cursor<'scan>>,
}
impl<'scan, T: TableColumnsServicePort> AsRef<[T::Cursor<'scan>]> for WholeColumns<'scan, T> {
    fn as_ref(&self) -> &[T::Cursor<'scan>] {
        &self.cursors
    }
}
impl<'scan, T: TableColumnsServicePort> From<WholeColumns<'scan, T>> for Vec<T::Cursor<'scan>> {
    fn from(columns: WholeColumns<'scan, T>) -> Self {
        columns.cursors
    }
}
