//! Candidate normalization at the language port boundary.

/// Canonicalize the linked languages' requested paths before host observation.
pub trait CandidateInventory: Send + Sync {
    /// Sort and deduplicate the collected paths.
    fn normalize(&self, entries: &mut crate::author::types::ProjectEntries);
}
