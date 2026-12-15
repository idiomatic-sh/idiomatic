//! Borrowed input for operators that bind named columns to physical readers.
use ryo_table::table::schema::Shape;

/// Physical relation and the schema that names its columns.
pub(crate) struct ShapedInput<'a, T> {
    /// Borrowed physical relation supplied by the worker.
    pub rows: &'a T,
    /// Logical columns bound at preparation.
    pub shape: &'a Shape,
}
