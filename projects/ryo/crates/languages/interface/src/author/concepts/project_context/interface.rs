//! Contract for querying immutable project entry observation batches.

use crate::author::types::{EntryObservation, FilePath, ObservedEntries, ObservedEntryState};

/// Exact-path lookups and receipt extraction over an `ObservedEntries` batch.
pub trait ProjectContextServicePort {
    /// Borrow every original observation in order, including duplicates.
    /// The host rejects any differing receipt before delivering project rows.
    fn receipt<'a>(&'a self, entries: &'a ObservedEntries) -> &'a [EntryObservation];

    /// Looks up the unique observed state of `path`, returning `Unknown` for duplicates or absent paths.
    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> ObservedEntryState;
}
