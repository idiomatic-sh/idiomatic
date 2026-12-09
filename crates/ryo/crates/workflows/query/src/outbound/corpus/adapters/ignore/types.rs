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
