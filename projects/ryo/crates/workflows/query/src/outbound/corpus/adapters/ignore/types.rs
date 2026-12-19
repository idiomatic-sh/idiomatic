//! Adapter-local types for the `ignore` corpus adapter.

use crate::outbound::corpus::types::{
    CorpusFile, CorpusInput, EntryIndex, OwnedCorpusEntry, ReadFailure, SkippedDirectories,
    StampedEntry,
};
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use std::path::PathBuf;

/// Resolved parent directories and final file path for one ancestor dependency check.
#[derive(Debug)]
pub(super) struct AncestorTarget {
    /// Intermediate ancestor subdirectories traversed before `file` (checked against symlinks).
    pub(super) dirs: Vec<PathBuf>,
    /// Final ancestor file path to validate and fingerprint.
    pub(super) file: PathBuf,
}

/// Shared immutable overlay and skip configuration cloned cheaply via `Arc` when re-rooting
/// [`super::adapter::CorpusIgnoreAdapter`] across dynamic per-request roots.
#[derive(Debug)]
pub(super) struct IgnoreCorpusShared {
    /// Overlay files served ahead of disk for reads, stats, and executable checks.
    pub(super) beside: Vec<CorpusFile>,
    /// O(1) index mapping overlay path to its last-occurrence index in `beside`.
    pub(super) beside_by_path: FxHashMap<FilePath, EntryIndex>,
    /// Directories skipped during walked discovery.
    pub(super) skipped: SkippedDirectories,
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
