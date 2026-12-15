//! Statement lowering helpers: named arguments, fragment lookup, and fragment scoping.
use crate::expansion::concepts::filters::service as filters;
use crate::expansion::concepts::state::service as state;
use crate::expansion::concepts::state::types::{
    ArgKeyRef, FragmentInstance, ModuleRef, ProgramScope,
};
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
        .find(|arg| state::arg_key_ref(ryo_ql_syntax::argument_name_text(&arg.name)) == arg_name)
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

/// Lower every declared parameter argument of a fragment invocation against `caller`.
pub(crate) fn lower_fragment_parameters(
    fragment: &FragmentProgram,
    arguments: &[Argument],
    caller: &ProgramScope<'_>,
) -> Result<Vec<PlanConstant>, ExpandedFailure> {
    let mut values = Vec::with_capacity(fragment.parameters.len());
    for declared in &fragment.parameters {
        let param_name =
            state::arg_key_ref(ryo_ql_syntax::written_parameter_text(&declared.parameter));
        let value = match find_named_arg(arguments, param_name) {
            Some(arg) => filters::lower_constant(arg, &caller.parameters)
                .map_err(ExpandedFailure::Lowering)?,
            None => PlanConstant::Absent,
        };
        values.push(value);
    }
    Ok(values)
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
pub(crate) struct FragmentScopes<I> {
    /// Shared with the expansion service.
    instruments: I,
}

impl<I: Instruments> FragmentScopes<I> {
    /// Bind scope construction to the selected instruments.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Build the inner [`ProgramScope`] for an instantiated fragment.
    pub(crate) fn build_fragment_scope<'p>(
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
