//! Adapter-local types for the `ignore` corpus adapter.

use rustc_hash::FxHashMap;
use ryo_language::ObservedEntryState;
use std::path::PathBuf;
use std::sync::Mutex;

/// Bounded per-corpus memo of physical entry observations keyed by native path.
#[derive(Debug, Default)]
pub(super) struct ObservedEntriesCache {
    /// Cached physical entry states, bounded by [`super::constants::OBSERVED_ENTRIES_CACHE`].
    pub(super) entries: Mutex<FxHashMap<PathBuf, ObservedEntryState>>,
}

/// Whether the directory walker descends into an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DescentDecision {
    /// Visit the entry and its descendants.
    Descend,
    /// Skip the entry.
    Skip,
}

/// Whether a disk file read remained consistent with its observed metadata stamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadStability {
    /// File length and metadata matched before and after reading.
    Stable,
    /// File changed concurrently while reading.
    Changed,
}
