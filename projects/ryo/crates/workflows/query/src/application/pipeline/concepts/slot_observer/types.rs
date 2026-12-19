//! Plain data controls for the narrow per-slot observer service.

/// Whether a corpus read performed through [`super::interface::SlotObserverServicePort::read_entry`]
/// should record the `query.query.read` measuring point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadMeasurement {
    /// Record one `query.query.read` span around the deferred shard file read.
    Measured,
    /// Perform the corpus read without recording a `query.query.read` span.
    Unmeasured,
}
