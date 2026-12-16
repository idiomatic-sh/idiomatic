//! Output of a bound literal table.

/// Write literal rows through the worker's selected output.
pub(crate) struct RowsWriter<'a, I, Writer>(
    /// Observer selected by the output policy.
    pub(super) &'a I,
    /// Active destination of the literal rows.
    pub(super) &'a mut Writer,
);
