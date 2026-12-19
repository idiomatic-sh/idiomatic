//! Select the access path for a compiled predicate.
use super::types::{AccessPath, CandidateSource, PredicateAdmission};

/// Decide whether to use an available index or scan the input.
pub trait SelectionAccessServicePort: Clone + Send + Sync {
    /// Choose an access path without changing predicate evaluation or diagnostics.
    fn build_selection(&self, source: CandidateSource, admission: PredicateAdmission)
    -> AccessPath;
}
