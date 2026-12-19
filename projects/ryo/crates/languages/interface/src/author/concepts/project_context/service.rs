//! Borrowed receipts and exact lookup over immutable entry observations.

use super::interface::ProjectContextServicePort;
use crate::author::types::{EntryObservation, FilePath, ObservedEntries, ObservedEntryState};
use instrumentation::{Instruments, PointName};

/// Bound lookup policy over the caller's immutable observations.
pub(super) struct ProjectContextService<I> {
    /// The recorder selected at registration.
    instruments: I,
}

impl<I: Instruments> ProjectContextService<I> {
    /// Keep the selected recorder for both access paths.
    pub(super) fn new(instruments: I) -> Self {
        instruments.clone().measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectContextService.new)
            )),
            || Self { instruments },
        )
    }
}

impl<I> ProjectContextServicePort for ProjectContextService<I>
where
    I: Instruments,
{
    fn receipt<'a>(&'a self, entries: &'a ObservedEntries) -> &'a [EntryObservation] {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectContextService.receipt)
            )),
            || entries.as_ref(),
        )
    }

    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> ObservedEntryState {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectContextService.state)
            )),
            || {
                let slice = entries.as_ref();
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
            },
        )
    }
}
