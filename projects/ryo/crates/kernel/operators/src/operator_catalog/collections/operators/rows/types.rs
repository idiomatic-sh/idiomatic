//! Output of a bound literal table.

/// Write literal rows through the worker's selected output.
#[derive(Clone, Copy, Debug, Default)]
pub struct RowsWriter<Worker = (), Destination = ()>(
    /// An active operation borrows the worker that selected it.
    pub(super) Worker,
    /// The current destination is borrowed only while writing.
    pub(super) Destination,
);
