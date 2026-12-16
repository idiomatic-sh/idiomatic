//! Borrow the selected observer and the active output frame together.

/// Publish a base table using the active worker's store.
#[derive(Clone, Copy, Debug)]
pub struct BaseWriter<I = (), Destination = ()>(
    /// The active observer is borrowed from this worker.
    pub(super) I,
    /// The current destination is borrowed only while writing.
    pub(super) Destination,
);
