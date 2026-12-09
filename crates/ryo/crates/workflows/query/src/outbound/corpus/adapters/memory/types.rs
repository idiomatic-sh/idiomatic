//! Adapter-local types for the in-memory corpus adapter.

use rustc_hash::FxHashSet;
use std::path::PathBuf;
use std::sync::Mutex;

/// Bounded per-corpus memo of native paths answered as `ObservedEntryState::Unknown`.
#[derive(Debug, Default)]
pub(super) struct UnknownObservations {
    /// Recorded unknown native paths, bounded by [`super::constants::UNKNOWN_OBSERVATIONS`].
    pub(super) paths: Mutex<FxHashSet<PathBuf>>,
}

/// Whether a candidate path lies strictly beneath a directory prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrefixRelation {
    /// The candidate is inside the directory prefix.
    Inside,
    /// The candidate is outside the directory prefix.
    Outside,
}
