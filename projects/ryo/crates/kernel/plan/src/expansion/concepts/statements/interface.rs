//! Statement lowering helpers: named arguments, fragment lookup, and fragment scoping.
use crate::expansion::concepts::state::types::{FragmentInstance, ProgramScope};
use crate::expansion::types::ExpandedFailure;
use ryo_operators::PlanConstant;
use ryo_ryoql::Argument;
use ryo_ryoql::FragmentProgram;

/// Statement lowering helpers: named arguments, fragment lookup, and fragment scoping.
pub(crate) trait StatementsServicePort: Send + Sync {
    /// Build the inner [`ProgramScope`] for an instantiated fragment.
    fn build_fragment_scope<'p>(
        &self,
        fragment: &'p FragmentProgram,
        instance: &FragmentInstance,
    ) -> ProgramScope<'p>;
    /// Lower every declared parameter argument of a fragment invocation against `caller`.
    fn lower_fragment_parameters(
        &self,
        fragment: &FragmentProgram,
        arguments: &[Argument],
        caller: &ProgramScope<'_>,
    ) -> Result<Vec<PlanConstant>, ExpandedFailure>;
}
