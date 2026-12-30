//! Composition entry point executing the shared binding contract harness.

use super::types::BindingContractVerifier;
use crate::binding::errors::BindingError;
use crate::binding::interface::QueryBindingServicePort;

/// Verify adapter metadata and input-refusal invariants on any [`QueryBindingServicePort`].
///
/// # Errors
/// Returns [`BindingError`] if `binding` fails to uphold its identity or refusal contracts.
pub fn check_binding_contract<B>(binding: &B) -> Result<(), BindingError>
where
    B: QueryBindingServicePort,
{
    BindingContractVerifier::new(binding).verify()
}
