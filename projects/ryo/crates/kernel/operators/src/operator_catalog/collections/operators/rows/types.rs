//! Output of a bound literal table.

/// Write literal rows through the worker's selected output.
pub(crate) struct RowsWriter<'a, Owner, Writer>(
    /// Worker providing the observer.
    pub(crate) &'a Owner,
    /// Active destination of the literal rows.
    pub(crate) &'a mut Writer,
);
