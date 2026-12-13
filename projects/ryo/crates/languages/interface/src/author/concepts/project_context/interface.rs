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

/// Canonicalize the linked languages' requested paths before host observation.
pub trait CandidateInventory: Send + Sync {
    /// Sort and deduplicate the collected paths.
    fn normalize(&self, entries: &mut crate::author::types::ProjectEntries);
}
