//! Contract for querying immutable project entry observation batches.

use crate::author::types::{EntryObservation, FilePath, ObservedEntries, ObservedEntryState};

/// Exact-path lookups and receipt extraction over an `ObservedEntries` batch.
pub trait ProjectContext {
    /// Borrows the stably sorted observation slice in exact receipt order.
    fn entries<'o>(&self, entries: &'o ObservedEntries) -> &'o [EntryObservation];

    /// Clones the exact ordered observation receipt.
    fn receipt(&self, entries: &ObservedEntries) -> Vec<EntryObservation>;

    /// Looks up the unique observed state of `path`, returning `Unknown` for duplicates or absent paths.
    fn state(&self, entries: &ObservedEntries, path: &FilePath) -> ObservedEntryState;
}

/// Compare a provider's observations and return the accepted receipt.
pub trait ProjectReceiptServicePort {
    /// The provider must preserve the complete sequence, including duplicate paths.
    fn entries<'o>(&self, entries: &'o ObservedEntries) -> &'o [EntryObservation];

    /// Copy the receipt into the project answer.
    fn receipt(&self, entries: &ObservedEntries) -> Vec<EntryObservation>;
}
