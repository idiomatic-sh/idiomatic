//! Admit observation bindings to the local source namespace.
use super::errors::ObservationInputsError;
use super::types::SeenObservationBindings;
use crate::check::types::BoundObservationInput;
use crate::check::types::NamedRelationSchema;
use ryo_relations::description::types::HostedRelation;
/// Admit observation bindings to the local source namespace.
pub trait ObservationInputsServicePort: Send + Sync {
    /// Validates non-catalog collisions and column uniqueness for one observation input.
    ///
    /// # Errors
    /// Returns the first invalid declaration or name collision.
    fn validate_local_input<'a>(
        &self,
        seen_bindings: &mut SeenObservationBindings<'a>,
        named: &[NamedRelationSchema],
        hosted: &[HostedRelation],
        input: &'a BoundObservationInput,
    ) -> Result<(), ObservationInputsError>;
}
