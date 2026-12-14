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
pub trait Expand: Send + Sync {
    /// Expand one pack into steps, relation declarations, planned rules, and unplanned rules.
    fn expand(&self, request: ExpandRequest<'_>) -> ExpandedPack;
}
