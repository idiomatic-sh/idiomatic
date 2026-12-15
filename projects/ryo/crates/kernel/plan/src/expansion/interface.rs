//! Expansion interface for lowering a pack into typed steps.

use crate::expansion::types::ExpandedPack;
use crate::lower::types::{DeclaredShape, PackPrograms};
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::BoundObservationInput;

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
pub(crate) struct ExpansionParts<R, U, F, J, T, S> {
    /// Relation lowering: context table calls, declared/bound descriptions, and interning.
    pub relations: R,
    /// Pack expansion: initialization, rollback, rule recording, and emit building.
    pub outputs: U,
    /// Statement lowering helpers: named arguments, fragment lookup, and fragment scoping.
    pub fragments: F,
    /// Pure construction of two-source `Select` calls from `join(...)` sugar arguments.
    pub joins: J,
    /// Scalar expressions, filters, projections, and constant argument lowering.
    pub conditions: T,
    /// Scope helpers, view extractors, and hash-consed step appending for pack expansion.
    pub scopes: S,
}
