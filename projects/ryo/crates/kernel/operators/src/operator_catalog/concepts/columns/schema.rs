//! Borrowed input for operators that bind named columns to physical readers.
use ryo_table::Shape;

/// Physical relation and the schema that names its columns.
pub(crate) struct ShapedInput<'a, T> {
    /// Borrowed physical relation supplied by the worker.
    pub rows: &'a T,
    /// Logical columns bound at preparation.
    pub shape: &'a Shape,
}
use crate::kernels::concepts::columns::schema::{INLINE_OPEN, OpenedColumn};
use ryo_table::{Count, TableColumns};
/// Cache each physical cursor against the reader that supplied it.
pub(crate) struct OpenedColumns<'a, T: TableColumns> {
    /// The sole source of cursors for this binding.
    pub(in crate::operator_catalog) reader: &'a T,
    /// Stack-resident entries.
    pub(in crate::operator_catalog) inline: [Option<OpenedColumn<T::Cursor<'a>>>; INLINE_OPEN],
    /// Populated inline slots.
    pub(in crate::operator_catalog) len: Count,
    /// Entries beyond the inline prefix.
    pub(in crate::operator_catalog) overflow: Vec<OpenedColumn<T::Cursor<'a>>>,
}
