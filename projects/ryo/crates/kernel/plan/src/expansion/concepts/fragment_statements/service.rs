//! Statement lowering helpers: named arguments, fragment lookup, and fragment scoping.
use super::interface::FragmentStatementsServicePort;
use super::types::FragmentParameters;
use crate::arguments::types::ArgKeyRef;
use crate::expansion::concepts::select_conditions::interface::SelectConditionsServicePort;
use crate::expansion::concepts::state::interface::StateServicePort;
use crate::expansion::concepts::state::types::{
    FragmentInstance, ModuleRef, ProgramScope, StepBinding,
};
use crate::expansion::constants::POINT_BUILD_FRAGMENT_SCOPE;
use crate::expansion::types::ExpandedFailure;
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;

use instrumentation::Instruments;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::operands::types::ParameterName;
use ryo_ryoql::program::types::{FragmentProgram, FragmentPrograms};
use ryo_ryoql::query_syntax::types::Argument;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_tokens::types::QuerySourceId;
use ryo_ryoql::query_tokens::types::QueryView;

/// Find the last argument with `arg_name`, if present.
fn find_named_arg<'a>(
    arguments: &'a [Argument],
    arg_name: ArgKeyRef<'_>,
) -> Option<&'a ArgumentValue> {
    arguments
        .iter()
        .rev()
        .find(|arg| ArgKeyRef(arg.name.as_ref()) == arg_name)
        .map(|arg| &arg.value)
}

/// Bind a fragment instance's imports, step inputs and parameter values.
#[derive(Clone, Debug)]
pub(super) struct FragmentStatementsService<I, C, S> {
    /// Shared with the expansion service.
    instruments: I,
    /// Resolve constants with the same parameter policy as selects.
    conditions: C,
    /// Binds imports by the same policy as root rules.
    scopes: S,
}

impl<I: Instruments, C: SelectConditionsServicePort, S: StateServicePort>
    FragmentStatementsService<I, C, S>
{
    /// Bind scope construction to the selected instruments.
    pub(super) const fn new(instruments: I, conditions: C, scopes: S) -> Self {
        Self {
            instruments,
            conditions,
            scopes,
        }
    }
}

impl<I: Instruments, C: SelectConditionsServicePort, S: StateServicePort>
    FragmentStatementsServicePort for FragmentStatementsService<I, C, S>
{
    /// Find the last argument with `arg_name` or return a `NotGiven` lowering failure.
    fn require_named_arg<'a>(
        &self,
        arguments: &'a [Argument],
        arg_name: ArgKeyRef<'_>,
    ) -> Result<&'a ArgumentValue, ExpandedFailure> {
        find_named_arg(arguments, arg_name).ok_or_else(|| {
            ExpandedFailure::Lowering(PlanLoweringError::NotGiven(WrittenText::from(
                arg_name.0.to_owned(),
            )))
        })
    }

    /// Resolve an imported fragment by exact module id or final path stem.
    fn lookup_fragment<'f>(
        &self,
        fragments: &'f FragmentPrograms,
        fragment_id: ModuleRef<'_>,
    ) -> Result<&'f FragmentProgram, ExpandedFailure> {
        let full = QuerySourceId::from(QueryView::from(fragment_id.0));
        if let Some(program) = fragments.0.get(&full) {
            return Ok(program);
        }
        if let Some((_, stem)) = fragment_id.0.rsplit_once('/') {
            let short = QuerySourceId::from(QueryView::from(stem));
            if let Some(program) = fragments.0.get(&short) {
                return Ok(program);
            }
        }
        Err(ExpandedFailure::Lowering(
            PlanLoweringError::UnknownFragment(WrittenText::from(fragment_id.0.to_owned())),
        ))
    }

    fn lower_fragment_parameters(
        &self,
        fragment: &FragmentProgram,
        arguments: &[Argument],
        caller: &ProgramScope<'_>,
    ) -> Result<FragmentParameters, ExpandedFailure> {
        let mut values = Vec::with_capacity(fragment.parameters.len());
        for declared in &fragment.parameters {
            let param_name = ArgKeyRef(declared.parameter.as_ref());
            let value = match find_named_arg(arguments, param_name) {
                Some(arg) => self
                    .conditions
                    .lower_constant(arg, &caller.parameters)
                    .map_err(ExpandedFailure::Lowering)?,
                None => PlanConstant::Absent,
            };
            values.push(value);
        }
        Ok(FragmentParameters(values))
    }

    fn build_fragment_scope<'p>(
        &self,
        fragment: &'p FragmentProgram,
        instance: &FragmentInstance,
    ) -> ProgramScope<'p> {
        let point = POINT_BUILD_FRAGMENT_SCOPE.into();
        self.instruments.measure(point, || {
            let mut inner_scope = self.scopes.import_scope(&fragment.imports);
            for (input, &step_num) in fragment.inputs.iter().zip(&instance.inputs) {
                let _prev = inner_scope
                    .steps
                    .insert(StepBinding(input.name.as_ref()), step_num);
            }
            for (declared, value) in fragment.parameters.iter().zip(&instance.values) {
                let spelling: &str = declared.parameter.as_ref();
                drop(
                    inner_scope
                        .parameters
                        .insert(ParameterName::from(spelling.to_owned()), value.clone()),
                );
            }
            inner_scope
        })
    }
}
