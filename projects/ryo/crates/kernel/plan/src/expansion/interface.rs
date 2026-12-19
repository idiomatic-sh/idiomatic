//! Expansion interface for lowering a pack into typed steps.

use crate::expansion::types::ExpandedPack;
use crate::lower::types::DeclaredShape;
use crate::lower::types::PackPrograms;
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::check::types::BoundObservationInput;

/// Context shared across every rule lowered in one pack.
#[derive(Debug)]
pub struct ExpandRequest<'a> {
    /// Pack of rules and parsed modules.
    pub pack: &'a PackPrograms,
    /// Hosted relations declared for the load or query.
    pub hosted: &'a [HostedRelation],
    /// Language-declared non-catalog relations.
    pub declared: &'a [DeclaredShape],
    /// Direct bound observation inputs (used by `judge` when checking a single query).
    pub bound_observations: &'a [BoundObservationInput],
}

/// Expands a pack into hash-consed steps and admitted shapes.
pub trait ExpansionServicePort: Send + Sync {
    /// Expand one pack into steps, relation declarations, planned rules, and unplanned rules.
    fn expand(&self, request: ExpandRequest<'_>) -> ExpandedPack;
}

/// The components that share a pack’s rule and fragment scopes.
#[derive(Debug)]
pub struct ExpansionParts<R, P, F, J, C, S> {
    /// Resolve input relations and identify the file inventory.
    pub relations: R,
    /// Record declared observations and resolve the written emit.
    pub pack: P,
    /// Statement lowering helpers: named arguments, fragment lookup, and fragment scoping.
    pub fragments: F,
    /// Pure construction of two-source `Select` calls from `join(...)` sugar arguments.
    pub joins: J,
    /// Scalar expressions, filters, projections, and constant argument lowering.
    pub conditions: C,
    /// Bind imports and required parameters for a rule.
    pub scopes: S,
}
