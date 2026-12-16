//! Borrow the selected observer and the active output frame together.

/// Publish a base table using the active worker's store.
#[derive(Clone, Copy, Debug, Default)]
pub struct BaseWriter<Worker = (), Destination = ()>(
    /// An active operation borrows the worker that selected it.
    pub(super) Worker,
    /// The current destination is borrowed only while writing.
    pub(super) Destination,
);
