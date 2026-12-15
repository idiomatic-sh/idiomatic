//! Worker components share the caller's recorder.
use crate::{prefix::interface::PrefixServicePort, snapshot::interface::SnapshotServicePort};

/// Construct only the graph the caller will use.
pub trait WorkerServicePort {
    /// Bind both directions of the prepared plan format.
    fn snapshots(self) -> impl SnapshotServicePort + Clone + Send + Sync;

    /// Bind active scans, deferred probes and materialization to the same lookup.
    fn prefix(self) -> impl PrefixServicePort;
}
