//! Borrow and copy the complete ordered observations for a language port.

use crate::author::types::{EntryObservation, ObservedEntries};

/// Borrow and copy the complete ordered observations for a language port.
pub trait ProjectReceiptServicePort {
    /// The provider must preserve the complete sequence, including duplicate paths.
    fn entries<'o>(&self, entries: &'o ObservedEntries) -> &'o [EntryObservation];

    /// Copy the receipt into the project answer.
    fn receipt(&self, entries: &ObservedEntries) -> Vec<EntryObservation>;
}
