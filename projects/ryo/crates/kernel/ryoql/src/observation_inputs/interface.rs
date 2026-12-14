//! Admit observation bindings to the local source namespace.
use super::errors::ObservationInputsError;
use crate::check::types::{BoundObservationInput, NamedRelationSchema, ObservationBindingName};
use ryo_relations::description::types::HostedRelation;
use std::collections::BTreeSet;
/// Admit observation bindings to the local source namespace.
pub trait ObservationInputs: Send + Sync {
    /// Validates non-catalog collisions and column uniqueness for one observation input.
    ///
    /// # Errors
    /// Returns the first invalid declaration or name collision.
    fn validate_local_input<'a>(
        &self,
        seen_bindings: &mut BTreeSet<&'a ObservationBindingName>,
        named: &[NamedRelationSchema],
        hosted: &[HostedRelation],
        input: &'a BoundObservationInput,
    ) -> Result<(), ObservationInputsError>;
}
