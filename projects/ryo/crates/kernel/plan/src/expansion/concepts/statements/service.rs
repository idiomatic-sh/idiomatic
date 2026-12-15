//! Statement lowering helpers: named arguments, fragment lookup, and fragment scoping.
use super::interface::StatementsServicePort;
use crate::arguments::types::ArgKeyRef;
use crate::expansion::concepts::select_conditions::interface::SelectConditionsServicePort;
use crate::expansion::concepts::state::service as state;
use crate::expansion::concepts::state::types::{FragmentInstance, ModuleRef, ProgramScope};
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::{PlanLoweringError, WrittenText};
use hashbrown::HashMap;
use instrumentation::Instruments;
use ryo_operators::PlanConstant;
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{Argument, ArgumentValue, FragmentProgram, QuerySourceId, QueryView};
use std::collections::BTreeMap;

/// Find the last argument with `arg_name`, if present.
pub(crate) fn find_named_arg<'a>(
    arguments: &'a [Argument],
    arg_name: ArgKeyRef<'_>,
) -> Option<&'a ArgumentValue> {
    arguments
        .iter()
        .rev()
        .find(|arg| ArgKeyRef(ryo_ql_syntax::argument_name_text(&arg.name).into()) == arg_name)
        .map(|arg| &arg.value)
}

/// Find the last argument with `arg_name` or return a `NotGiven` lowering failure.
pub(crate) fn require_named_arg<'a>(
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
pub(crate) fn lookup_fragment<'f>(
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

/// Bind a fragment instance's imports, step inputs and parameter values.
#[derive(Debug)]
pub(super) struct StatementsService<I, C> {
    /// Shared with the expansion service.
    instruments: I,
    /// Resolve constants with the same parameter policy as selects.
    conditions: C,
}

impl<I: Instruments, C: SelectConditionsServicePort> StatementsService<I, C> {
    /// Bind scope construction to the selected instruments.
    pub(super) const fn new(instruments: I, conditions: C) -> Self {
        Self {
            instruments,
            conditions,
        }
    }
}

impl<I: Instruments, C: SelectConditionsServicePort> StatementsServicePort
    for StatementsService<I, C>
{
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
        let point = concat!(module_path!(), stringify!(::build_fragment_scope)).into();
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
