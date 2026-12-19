//! Plain internal types owned by the on-disk `cache` adapter.

use crate::outbound::cache::types::{CacheFailure, CacheOutcome, Kept, KeptRecord};

/// Domain classification of decoding an existing `findings.bin` during `keep`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ExistingStoreDecode {
    /// Existing store matched the active build and decoded cleanly.
    Valid(Kept),
    /// Existing store was validly framed for a different build and may be replaced.
    OtherBuild,
    /// Existing store was corrupt and must not be silently overwritten.
    Corrupt(CacheFailure),
}

/// Result of attempting to read raw bytes from `findings.bin`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RawReadOutcome {
    /// File was read cleanly.
    Found(KeptRecord),
    /// File did not exist.
    Missing,
    /// File existed or could not be opened/read (degrades to empty store).
    Unreadable,
}

/// Decoded store snapshot paired with its telemetry outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReadStoreResult {
    /// Decoded scopes (empty when absent, unreadable, or corrupt).
    pub(super) kept: Kept,
    /// Telemetry outcome describing why `kept` is loaded, empty, unreadable, or corrupt.
    pub(super) outcome: CacheOutcome,
}

/// Result of attempting to persist a merged cache snapshot to disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WriteOutcome {
    /// New bytes were written, synced, and atomically persisted.
    Written,
    /// Encoded bytes matched the existing file so no disk write occurred.
    Unchanged,
}
