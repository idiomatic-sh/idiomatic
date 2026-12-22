//! Predicates over one correlated capture tuple.
use crate::anchor_match::schema::GuardTest;

/// Whether all operands exist and the comparison succeeds.
type Accepted = bool;
/// Evaluate predicates with only the columns they request.
pub trait GuardsServicePort {
    /// Test one predicate on a candidate.
    fn accepts(&self, test: GuardTest<'_>) -> Accepted;
}
