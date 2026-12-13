//! Exact lookup over immutable entry observations.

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

/// Receipt operations for a registered language port.
#[derive(Debug)]
pub struct ProjectReceiptService<C, I> {
    /// Observation policy selected by the language root.
    context: C,
    /// Recorder shared with the port.
    instruments: I,
}

impl<C: ProjectContext, I: instrumentation::Instruments> ProjectReceiptService<C, I> {
    /// Bind the project's observation reader to its worker.
    #[must_use = "use the bound reader to return observation receipts"]
    pub const fn new(context: C, instruments: I) -> Self {
        Self {
            context,
            instruments,
        }
    }
}

impl<C: ProjectContext, I: instrumentation::Instruments>
    crate::connection::concepts::project_receipt::interface::ProjectReceiptServicePort
    for ProjectReceiptService<C, I>
{
    fn entries<'o>(&self, entries: &'o ObservedEntries) -> &'o [EntryObservation] {
        self.context.entries(entries)
    }

    fn receipt(&self, entries: &ObservedEntries) -> Vec<EntryObservation> {
        self.instruments.measure_leaf(
            instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ProjectReceiptService.receipt)
            )),
            || self.context.receipt(entries),
        )
    }
}
