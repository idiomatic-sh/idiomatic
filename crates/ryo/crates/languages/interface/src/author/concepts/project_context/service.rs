//! Stateless service implementing exact-path lookup over `ObservedEntries`.

use super::interface::ProjectContext;
use crate::author::types::{EntryObservation, FilePath, ObservedEntries, ObservedEntryState};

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
