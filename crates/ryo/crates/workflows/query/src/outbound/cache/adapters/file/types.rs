//! Plain internal types owned by the on-disk `cache` adapter.

/// Result of attempting to persist a merged cache snapshot to disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WriteOutcome {
    /// New bytes were written, synced, and atomically persisted.
    Written,
    /// Encoded bytes matched the existing file so no disk write occurred.
    Unchanged,
}
