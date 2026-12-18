//! Adapter-local types for the `ignore` corpus adapter.

use super::constants::OBSERVED_ENTRIES_CACHE;
use crate::outbound::corpus::types::{
    CorpusInput, ObservationLimit, ObservationStatus, OwnedCorpusEntry, ReadFailure, StampedEntry,
};
use rustc_hash::FxHashMap;
use ryo_language::author::types::{FilePath, ObservedEntryState};
use std::path::PathBuf;
use std::sync::Mutex;

/// Synchronized state inside [`ObservedEntriesCache`].
#[derive(Debug, Default)]
pub(super) struct ObservedEntriesState {
    /// Cached physical entry states, bounded by `ObservedEntriesCache::limit`.
    pub(super) entries: FxHashMap<PathBuf, ObservedEntryState>,
    /// Explicit completeness marker so hitting the bound is never silent.
    pub(super) status: ObservationStatus,
}

/// Bounded per-corpus memo of physical entry observations keyed by native path.
#[derive(Debug)]
pub(super) struct ObservedEntriesCache {
    /// Synchronized physical entry map and overflow marker.
    pub(super) state: Mutex<ObservedEntriesState>,
    /// Maximum number of distinct observed entries retained.
    pub(super) limit: ObservationLimit,
}

impl Default for ObservedEntriesCache {
    fn default() -> Self {
        Self {
            state: Mutex::new(ObservedEntriesState::default()),
            limit: ObservationLimit(OBSERVED_ENTRIES_CACHE),
        }
    }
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

/// One unreadable entry recorded during parallel repository walking.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct UnreadableWalkEntry {
    /// Repository-relative path (or diagnostic spelling when non-UTF-8).
    pub(super) path: FilePath,
    /// Original walker or UTF-8 failure wording.
    pub(super) reason: ReadFailure,
}

/// One item emitted by parallel directory walking before deterministic sorting.
#[derive(Debug)]
pub(super) enum WalkItem {
    /// Readable regular file with its observed metadata stamp.
    Available(StampedEntry),
    /// Per-entry walk or non-UTF-8 unreadable diagnostic.
    Unreadable(UnreadableWalkEntry),
}

/// Result of walking a repository root: sorted readable entries plus sorted per-entry unreadables.
#[derive(Debug)]
pub(super) struct WalkedRoot {
    /// Readable regular files sorted by canonical path.
    pub(super) available: Vec<StampedEntry>,
    /// Unreadable directories, entries, or ignore-file errors sorted by `(path, reason)`.
    pub(super) unreadable: Vec<UnreadableWalkEntry>,
}

impl From<WalkedRoot> for Vec<CorpusInput> {
    fn from(walked: WalkedRoot) -> Self {
        let mut inputs: Self = walked
            .available
            .into_iter()
            .map(|entry| CorpusInput::Available(OwnedCorpusEntry::Stamped(entry)))
            .collect();
        inputs.extend(
            walked
                .unreadable
                .into_iter()
                .map(|entry| CorpusInput::Unreadable {
                    path: entry.path,
                    reason: entry.reason,
                }),
        );
        inputs
    }
}
