//! Binds a call's named inputs and scalar parameters to a fragment signature.
use crate::binding::types::BoundArguments;
use crate::linking::errors::LinkingError;
use crate::operation_shapes::types::ArgumentSlot;
use crate::program::types::FragmentProgram;
use crate::program::types::ParameterDeclaration;
use crate::query_syntax::types::Call;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::StepName;
use crate::remapping::types::ParameterCheck;

///
/// # Errors
/// Returns the located diagnostic for an invalid invocation.

/// Binds a call's named inputs and scalar parameters to a fragment signature.
pub trait BindingServicePort: Send + Sync {
    /// Binds a call's named inputs and scalar parameters to a fragment signature.
    ///
    /// # Errors
    /// Returns the located diagnostic for an invalid invocation.
    fn bind_arguments(
        &self,
        root_parameters: &[ParameterDeclaration],
        source: &QuerySourceId,
        fragment: &FragmentProgram,
        call: &Call,
        preceding: &[StepName],
        inherited: &BoundArguments,
        trace: &[QueryTraceSite],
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
        source: &QuerySourceId,
        trace: &[QueryTraceSite],
        strictness: ParameterCheck,
    ) -> Result<(), LinkingError>;
}
