//! Output of a bound literal table.

/// Write literal rows through the worker's selected output.
#[derive(Clone, Copy, Debug)]
pub struct RowsWriter<I = (), Destination = ()>(
    /// The active observer is borrowed from this worker.
    pub(super) I,
    /// The current destination is borrowed only while writing.
    pub(super) Destination,
);
