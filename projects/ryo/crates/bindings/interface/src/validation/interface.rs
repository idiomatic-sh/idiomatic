//! Measured request validation service port shared across host-language bindings.

use crate::binding::errors::BindingError;
use crate::binding::types::Request;

/// Contract validating structural invariants and recursive parameter budgets on a [`Request`].
pub trait ValidationServicePort: Send + Sync {
    /// Validate `request` before binding evaluation begins.
    ///
    /// # Errors
    /// Returns [`BindingError`] when entries are empty, identifiers/paths/keys are blank,
    /// rule identifiers collide, or recursive parameter trees exceed depth/node budgets.
    fn validate(&self, request: &Request) -> Result<(), BindingError>;
}
