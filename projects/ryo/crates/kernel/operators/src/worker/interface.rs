//! Components configured by the caller before the worker starts.
use crate::{SnapshotServicePort, prefix::interface::PrefixServicePort};
use instrumentation::Instruments;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Construction consumes the inputs exactly once.
pub trait WorkerServicePort<D> {
    /// Bind both directions of the prepared plan format.
    fn snapshots<I>(self) -> impl SnapshotServicePort + Clone + Send + Sync
    where
        I: Instruments,
        D: Into<(I,)>;

    /// Bind active scans, deferred probes and materialization to the same lookup.
    fn prefix<I, L>(self) -> impl PrefixServicePort
    where
        I: Instruments,
        L: TreeLookupServicePort,
        D: Into<(I, L)>;
}
