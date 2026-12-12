//! Candidate inventory normalization and exact lookup over immutable entry observations.

use super::interface::ProjectContext;
use crate::author::types::ProjectEntries;
use crate::author::types::{EntryObservation, FilePath, ObservedEntries, ObservedEntryState};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};

/// Stateless unit service for `ProjectContext` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProjectContextService;

impl ProjectContext for ProjectContextService {
    fn entries<'o>(&self, entries: &'o ObservedEntries) -> &'o [EntryObservation] {
        entries.as_slice()
    }

    fn receipt(&self, entries: &ObservedEntries) -> Vec<EntryObservation> {
        entries.as_slice().to_vec()
    }

    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> ObservedEntryState {
        let slice = entries.as_slice();
        let Ok(index) = slice.binary_search_by(|entry| entry.path.cmp(path)) else {
            return ObservedEntryState::Unknown;
        };
        let duplicate_before = index
            .checked_sub(1_usize)
            .and_then(|previous| slice.get(previous))
            .is_some_and(|entry| entry.path == *path);
        let duplicate_after = slice
            .get(index.saturating_add(1_usize))
            .is_some_and(|entry| entry.path == *path);
        if duplicate_before || duplicate_after {
            return ObservedEntryState::Unknown;
        }
        slice
            .get(index)
            .map_or(ObservedEntryState::Unknown, |entry| entry.state)
    }
}

/// Canonicalizes a batch of requested paths before the host observes their states.
pub(crate) struct CandidateInventory<'i, I: Instruments> {
    /// Worker kit of the requesting port.
    instruments: &'i I,
}

impl<'i, I: Instruments> CandidateInventory<'i, I> {
    /// Binds the requesting worker.
    pub(crate) fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }

    /// Sorts requested paths in place and removes repeats, keeping observation receipts untouched.
    pub(crate) fn normalize(&self, entries: &mut ProjectEntries) {
        if entries.0.len() < 2 {
            return;
        }
        let count = CountAmount::from(u64::try_from(entries.0.len()).unwrap_or(u64::MAX));
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::ProjectCandidates));
        entries.0.sort();
        entries.0.dedup();
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: count,
            }],
        );
    }
}
