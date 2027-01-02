//! Request validation service contract enforcing structural and recursive parameter bounds.

use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::Request;

/// Validates structural invariants and recursive parameter budgets on a [`Request`].
pub(crate) trait ValidationServicePort: Send + Sync {
    /// Validate `request` before binding evaluation begins.
    ///
    /// # Errors
    /// Returns [`BindingError`] when entries are empty, identifiers/paths/keys are blank,
    /// rule identifiers collide, or recursive parameter trees exceed depth/node budgets.
    fn validate(&self, request: &Request) -> Result<(), BindingError>;
}
