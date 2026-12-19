//! Decide when a projection must discard duplicate tuples.
use super::types::{ProjectionFacts, RowDelivery};

/// Select the row delivery semantics of a bound projection.
pub trait SelectUniquenessServicePort: Clone + Send + Sync {
    /// Retain all rows when the projection preserves uniqueness or multiplicity matters.
    fn select_multiplicity(&self, facts: ProjectionFacts) -> RowDelivery;
}
