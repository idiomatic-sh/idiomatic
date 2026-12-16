//! Decide whether known tree vocabulary or filled facts exclude a predicate.
use crate::compare::types::Scalar;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::stops::types::{FactPredicate, StopAnswer};

/// Inspect only the read-only inputs already supplied by the active worker.
pub trait SetsServicePort {
    /// Evaluate positive kind tests against the current tree vocabulary.
    fn excludes_kinds(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        test: &Scalar,
    ) -> StopAnswer;
    /// Check known rows and native field names without requesting a fill.
    fn excludes_facts(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        predicate: FactPredicate<'_>,
    ) -> StopAnswer;
}
