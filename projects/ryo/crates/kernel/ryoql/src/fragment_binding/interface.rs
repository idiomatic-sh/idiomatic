//! Binds a call's named inputs and scalar parameters to a fragment signature.
use crate::fragment_binding::types::BoundArguments;
use crate::fragment_binding::types::CallSite;
use crate::linking::errors::LinkingError;
use crate::operation_shapes::types::ArgumentSlot;
use crate::program::types::FragmentProgram;
use crate::program::types::ParameterDeclaration;
use crate::query_syntax::types::Call;

use crate::query_tokens::types::StepName;
use crate::remapping::types::ParameterCheck;

/// Binds a call's named inputs and scalar parameters to a fragment signature.
pub trait FragmentBindingServicePort: Send + Sync {
    /// Binds a call's named inputs and scalar parameters to a fragment signature.
    ///
    /// # Errors
    /// Returns the located diagnostic for an invalid invocation.
    fn bind_arguments(
        &self,
        root_parameters: &[ParameterDeclaration],
        site: CallSite<'_>,
        fragment: &FragmentProgram,
        call: &Call,
        preceding: &[StepName],
        inherited: &BoundArguments,
    ) -> Result<BoundArguments, LinkingError>;

    /// Substitutes fragment arguments and resolves relation inputs at a call site using pre-resolved input slots.
    ///
    /// # Errors
    /// Reports the first invalid declaration or call with its source location.
    fn remap_call_with_inputs(
        &self,
        input_slots: &[ArgumentSlot],
        call: &mut Call,
        bindings: &BoundArguments,
        preceding: &[StepName],
        site: CallSite<'_>,
        strictness: ParameterCheck,
    ) -> Result<(), LinkingError>;
}
