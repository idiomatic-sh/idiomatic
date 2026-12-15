//! Statement lowering helpers: named arguments, fragment lookup, and fragment scoping.
use super::interface::FragmentStatementsServicePort;
use crate::arguments::types::ArgKeyRef;
use crate::expansion::concepts::select_conditions::interface::SelectConditionsServicePort;
use crate::expansion::concepts::state::service as state;
use crate::expansion::concepts::state::types::{FragmentInstance, ModuleRef, ProgramScope};
use crate::expansion::constants::POINT_BUILD_FRAGMENT_SCOPE;
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::{PlanLoweringError, WrittenText};
use hashbrown::HashMap;
use instrumentation::Instruments;
use ryo_operators::PlanConstant;
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{Argument, ArgumentValue, FragmentProgram, QuerySourceId, QueryView};
use std::collections::BTreeMap;

/// Find the last argument with `arg_name`, if present.
fn find_named_arg<'a>(
    arguments: &'a [Argument],
    arg_name: ArgKeyRef<'_>,
) -> Option<&'a ArgumentValue> {
    arguments
        .iter()
        .rev()
        .find(|arg| ArgKeyRef(ryo_ql_syntax::argument_name_text(&arg.name).into()) == arg_name)
        .map(|arg| &arg.value)
}

/// Bind a fragment instance's imports, step inputs and parameter values.
#[derive(Clone, Debug)]
pub(super) struct FragmentStatementsService<I, C> {
    /// Shared with the expansion service.
    instruments: I,
    /// Resolve constants with the same parameter policy as selects.
    conditions: C,
}

impl<I: Instruments, C: SelectConditionsServicePort> FragmentStatementsService<I, C> {
    /// Bind scope construction to the selected instruments.
    pub(super) const fn new(instruments: I, conditions: C) -> Self {
        Self {
            instruments,
            conditions,
        }
    }
}

impl<I: Instruments, C: SelectConditionsServicePort> FragmentStatementsServicePort
    for FragmentStatementsService<I, C>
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
        fragments: &'f BTreeMap<QuerySourceId, FragmentProgram>,
        fragment_id: ModuleRef<'_>,
    ) -> Result<&'f FragmentProgram, ExpandedFailure> {
        let full = QuerySourceId::from(QueryView::from(fragment_id.0));
        if let Some(program) = fragments.get(&full) {
            return Ok(program);
        }
        if let Some((_, stem)) = fragment_id.0.rsplit_once('/') {
            let short = QuerySourceId::from(QueryView::from(stem));
            if let Some(program) = fragments.get(&short) {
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
    ) -> Result<Vec<PlanConstant>, ExpandedFailure> {
        let mut values = Vec::with_capacity(fragment.parameters.len());
        for declared in &fragment.parameters {
            let param_name =
                ArgKeyRef(ryo_ql_syntax::written_parameter_text(&declared.parameter).into());
            let value = match find_named_arg(arguments, param_name) {
                Some(arg) => self
                    .conditions
                    .lower_constant(arg, &caller.parameters)
                    .map_err(ExpandedFailure::Lowering)?,
                None => PlanConstant::Absent,
            };
            values.push(value);
        }
        Ok(values)
    }

    fn build_fragment_scope<'p>(
        &self,
        fragment: &'p FragmentProgram,
        instance: &FragmentInstance,
    ) -> ProgramScope<'p> {
        let point = POINT_BUILD_FRAGMENT_SCOPE.into();
        self.instruments.measure(point, || {
            let mut inner_scope = ProgramScope {
                imports: state::collect_imports(&fragment.imports),
                steps: HashMap::new(),
                parameters: HashMap::new(),
            };
            for (input, &step_num) in fragment.inputs.iter().zip(&instance.inputs) {
                let _prev = inner_scope.steps.insert(
                    state::step_binding(ryo_ql_syntax::written_name_text(&input.name)),
                    step_num,
                );
            }
            for (declared, value) in fragment.parameters.iter().zip(&instance.values) {
                drop(inner_scope.parameters.insert(
                    state::parameter_name(ryo_ql_syntax::written_parameter_text(
                        &declared.parameter,
                    )),
                    value.clone(),
                ));
            }
            inner_scope
        })
    }
}
