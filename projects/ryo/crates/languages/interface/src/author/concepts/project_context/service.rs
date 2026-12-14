//! Candidate inventory normalization and exact lookup over immutable entry observations.

use super::interface::ProjectContextServicePort;
use crate::author::types::ProjectEntries;
use crate::author::types::{EntryObservation, FilePath, ObservedEntries, ObservedEntryState};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};

/// Bound lookup policy over the caller's immutable observations.
pub(super) struct ProjectContextService<I> {
    /// The recorder selected at registration.
    instruments: I,
}

impl<I: Instruments> ProjectContextService<I> {
    /// Keep the selected recorder for both access paths.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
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
            || entries.as_slice(),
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
            },
        )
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
