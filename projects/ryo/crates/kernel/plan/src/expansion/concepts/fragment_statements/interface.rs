//! Statement lowering helpers: named arguments, fragment lookup, and fragment scoping.
use crate::arguments::types::ArgKeyRef;
use crate::expansion::concepts::state::types::ModuleRef;
use crate::expansion::concepts::state::types::{FragmentInstance, ProgramScope};
use crate::expansion::types::ExpandedFailure;
use ryo_operators::compare::types::PlanConstant;
use ryo_ryoql::program::types::FragmentProgram;
use ryo_ryoql::query_syntax::types::Argument;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use std::collections::BTreeMap;

/// Statement lowering helpers: named arguments, fragment lookup, and fragment scoping.
pub trait FragmentStatementsServicePort: Send + Sync {
    /// Find the last argument with `arg_name` or return a `NotGiven` lowering failure.
    ///
    /// # Errors
    /// Returns a refusal when the requested argument is missing.
    fn require_named_arg<'a>(
        &self,
        arguments: &'a [Argument],
        arg_name: ArgKeyRef<'_>,
    ) -> Result<&'a ArgumentValue, ExpandedFailure>;
    /// Resolve an imported fragment by exact module id or final path stem.
    ///
    /// # Errors
    /// Returns a refusal when the imported fragment cannot be resolved.
    fn lookup_fragment<'f>(
        &self,
        fragments: &'f BTreeMap<QuerySourceId, FragmentProgram>,
        fragment_id: ModuleRef<'_>,
    ) -> Result<&'f FragmentProgram, ExpandedFailure>;
    /// Build the inner [`ProgramScope`] for an instantiated fragment.
    fn build_fragment_scope<'p>(
        &self,
        fragment: &'p FragmentProgram,
        instance: &FragmentInstance,
    ) -> ProgramScope<'p>;
    /// Lower every declared parameter argument of a fragment invocation against `caller`.
    ///
    /// # Errors
    /// Returns a refusal when a supplied parameter cannot be lowered.
    fn lower_fragment_parameters(
        &self,
        fragment: &FragmentProgram,
        arguments: &[Argument],
        caller: &ProgramScope<'_>,
    ) -> Result<Vec<PlanConstant>, ExpandedFailure>;
}
