//! Output of a bound literal table.

/// Write literal rows through the worker's selected output.
pub(crate) struct RowsWriter<'a, Owner, Writer>(
    /// Worker providing the observer.
    pub(super) &'a Owner,
    /// Active destination of the literal rows.
    pub(super) &'a mut Writer,
);
