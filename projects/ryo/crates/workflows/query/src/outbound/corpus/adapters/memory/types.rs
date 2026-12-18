//! Adapter-local types for the in-memory corpus adapter.

use super::constants::UNKNOWN_OBSERVATIONS;
use crate::outbound::corpus::types::{ObservationLimit, ObservationStatus};
use rustc_hash::FxHashSet;
use std::path::PathBuf;
use std::sync::Mutex;

/// Synchronized state inside [`UnknownObservations`].
#[derive(Debug, Default)]
pub(super) struct UnknownObservationsState {
    /// Recorded unknown native paths, bounded by `UnknownObservations::limit`.
    pub(super) paths: FxHashSet<PathBuf>,
    /// Explicit completeness marker so hitting the bound is never silent.
    pub(super) status: ObservationStatus,
}

/// Bounded per-corpus memo of native paths answered as `ObservedEntryState::Unknown`.
#[derive(Debug)]
pub(super) struct UnknownObservations {
    /// Synchronized unknown-path set and overflow marker.
    pub(super) state: Mutex<UnknownObservationsState>,
    /// Maximum number of distinct unknown paths retained.
    pub(super) limit: ObservationLimit,
}

impl Default for UnknownObservations {
    fn default() -> Self {
        Self {
            state: Mutex::new(UnknownObservationsState::default()),
            limit: ObservationLimit(UNKNOWN_OBSERVATIONS),
        }
    }
}
