//! Lowering of `let` bindings, `select` queries, operator calls, and memoized fragments.

use crate::expansion::concepts::filters::service::{
    lower_constant, lower_select_condition, lower_selected_columns,
};
use crate::expansion::concepts::join::service::lower_join_call;
use crate::expansion::concepts::operators::service::build_operator_call;
use crate::expansion::concepts::relations::service::{
    lower_base, lower_relation_arg, lower_step_named,
};
use crate::expansion::concepts::state::service::push_step;
use crate::expansion::concepts::state::service::{
    arg_key_ref, collect_imports, lookup_step, operator_spelling, parameter_name, relation_key_ref,
    step_binding,
};
use crate::expansion::concepts::state::types::{
    ArgKey, ArgKeyRef, FragmentAlias, FragmentInstance, LoweredArg, LoweredArgValue, ModuleId,
    ModuleRef, PackExpander, ProgramScope,
};
use crate::expansion::constants::{ARG_FROM, RELATION_ARGUMENTS};
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::{PlanLoweringError, RuleContext, WrittenText};
use ryo_operators::{
    CountMark, OperatorCall, OperatorCatalog, OperatorLookup, OperatorName, OperatorWord,
    PlanConstant, ProbeMark, SelectArguments, SelectSource, StepNumber,
};
use ryo_relations::Catalog;
use ryo_ryoql::syntax::service::{
    argument_name_text, operation_name_text, step_spelling_text, written_name_text,
    written_parameter_text, written_relation_text,
};
use ryo_ryoql::{
    Argument, Attribution, Call, Expression, FragmentProgram, Joining, LetStep, QuerySource,
    QuerySourceId, QuerySpan, QueryView, Select, SourceReference,
};
use std::collections::BTreeMap;

/// Borrowed call-site details for inlining one imported fragment.
struct FragmentCall<'p> {
    /// Imported module identifier.
    name: ModuleRef<'p>,
    /// Parsed fragment program.
    fragment: &'p FragmentProgram,
    /// Call-site arguments.
    arguments: &'p [Argument],
    /// Enclosing attribution.
    origin: &'p Attribution,
    /// Call-site span.
    span: QuerySpan,
}

/// Lower every `let` statement in order, recording each bound step name.
pub(crate) fn lower_lets<'p, C, O>(
    expander: &mut PackExpander<'_, C, O>,
    scope: &mut ProgramScope<'p>,
    context: &RuleContext,
    lets: &'p [LetStep],
    origin: &Attribution,
) -> Result<(), ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    for step in lets {
        let step_num = lower_expression(
            expander,
            scope,
            context,
            &step.expression,
            origin,
            step.span,
        )?;
        let name = step_binding(step_spelling_text(&step.name.0));
        let _prev = scope.steps.insert(name, step_num);
    }
    Ok(())
}

/// Lower one `let` expression (`Select` or `Call`).
fn lower_expression<'p, C, O>(
    expander: &mut PackExpander<'_, C, O>,
    scope: &ProgramScope<'p>,
    context: &RuleContext,
    written: &'p Expression,
    origin: &Attribution,
    span: QuerySpan,
) -> Result<StepNumber, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    match written {
        Expression::Select(select) => lower_select(expander, scope, context, select, origin, span),
        Expression::Call(call) => lower_call(expander, scope, context, call, origin),
    }
}

/// Lower a `select` expression into an [`OperatorCall::Select`] step.
fn lower_select<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    scope: &ProgramScope<'_>,
    context: &RuleContext,
    select: &Select,
    origin: &Attribution,
    span: QuerySpan,
) -> Result<StepNumber, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    let columns = lower_selected_columns(&select.columns, &scope.parameters)
        .map_err(ExpandedFailure::Lowering)?;
    let mut sources = vec![lower_source(
        expander,
        scope,
        context,
        &select.from,
        origin,
    )?];
    if let Joining::Joined(join) = &select.join {
        sources.push(lower_source(
            expander,
            scope,
            context,
            &join.source,
            origin,
        )?);
    }
    let condition =
        lower_select_condition(select, &scope.parameters).map_err(ExpandedFailure::Lowering)?;
    let call = OperatorCall::Select(SelectArguments {
        sources,
        columns,
        condition,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    push_step(expander, call, None, None, origin, span)
}

/// Lower one source reference of a `select` (`"relation"` or earlier step).
fn lower_source<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    scope: &ProgramScope<'_>,
    context: &RuleContext,
    source: &QuerySource,
    origin: &Attribution,
) -> Result<SelectSource, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    let step = match &source.reference {
        SourceReference::Relation(relation) => lower_base(
            expander,
            context,
            relation_key_ref(written_relation_text(relation)),
            origin,
            source.span,
        )?,
        SourceReference::Step(name) => lower_step_named(
            expander,
            scope,
            context,
            step_binding(step_spelling_text(&name.0)),
            origin,
            source.span,
        )?,
    };
    Ok(SelectSource {
        step,
        alias: source.alias.clone(),
    })
}

/// Lower a `Call` expression: imported fragment, `join(...)`, or one of the catalog operators.
fn lower_call<'p, C, O>(
    expander: &mut PackExpander<'_, C, O>,
    scope: &ProgramScope<'p>,
    context: &RuleContext,
    call: &'p Call,
    origin: &Attribution,
) -> Result<StepNumber, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    let operator = operator_spelling(operation_name_text(&call.name));
    if let Some(&fragment_id) = scope.imports.get(&FragmentAlias(operator.0)) {
        let program = lookup_fragment(expander.fragments, fragment_id)?;
        let invocation = FragmentCall {
            name: fragment_id,
            fragment: program,
            arguments: &call.arguments,
            origin,
            span: call.span,
        };
        return inline_fragment(expander, scope, context, &invocation);
    }
    let op_lookup = expander.operators.find(OperatorWord::from(operator.0));
    if matches!(op_lookup, OperatorLookup::Named(OperatorName::Join)) {
        return lower_join_call(expander, scope, context, &call.arguments, origin, call.span);
    }
    let is_rows = matches!(op_lookup, OperatorLookup::Named(OperatorName::Rows));
    let deduped = deduplicate_args(&call.arguments);
    let mut lowered_args = Vec::with_capacity(deduped.len());
    let mut written_inputs = Vec::new();
    for arg in deduped {
        let name = arg_key_ref(argument_name_text(&arg.name));
        let value = if RELATION_ARGUMENTS.contains(&name.0) && !(name.0 == ARG_FROM && is_rows) {
            let step = lower_relation_arg(expander, scope, context, &arg.value, origin, call.span)?;
            written_inputs.push(step);
            LoweredArgValue::Step(step)
        } else {
            let val =
                lower_constant(&arg.value, &scope.parameters).map_err(ExpandedFailure::Lowering)?;
            LoweredArgValue::Constant(val)
        };
        lowered_args.push(LoweredArg {
            name: ArgKey(name.0.to_owned()),
            value,
        });
    }
    let op_call = build_operator_call(op_lookup, operator, lowered_args, written_inputs)
        .map_err(ExpandedFailure::Lowering)?;
    push_step(expander, op_call, None, None, origin, call.span)
}

/// Deduplicate call arguments keeping each name at its first position with its last value.
fn deduplicate_args(arguments: &[Argument]) -> Vec<&Argument> {
    let mut kept: Vec<&Argument> = Vec::with_capacity(arguments.len());
    for arg in arguments {
        let arg_name = arg_key_ref(argument_name_text(&arg.name));
        if let Some(existing) = kept
            .iter_mut()
            .find(|earlier| arg_key_ref(argument_name_text(&earlier.name)) == arg_name)
        {
            *existing = arg;
        } else {
            kept.push(arg);
        }
    }
    kept
}

/// Resolve an imported fragment by exact module id or final path stem.
fn lookup_fragment<'f>(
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

/// Inline an imported fragment with memoization on `(fragment, inputs, values)`.
fn inline_fragment<'p, C, O>(
    expander: &mut PackExpander<'_, C, O>,
    caller: &ProgramScope<'p>,
    context: &RuleContext,
    invocation: &FragmentCall<'p>,
) -> Result<StepNumber, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    let fragment = invocation.fragment;
    let find_arg = |arg_name: ArgKeyRef<'_>| {
        invocation
            .arguments
            .iter()
            .rev()
            .find(|arg| arg_key_ref(argument_name_text(&arg.name)) == arg_name)
    };
    let mut inputs = Vec::with_capacity(fragment.inputs.len());
    for input in &fragment.inputs {
        let input_name = arg_key_ref(written_name_text(&input.name));
        let arg = find_arg(input_name).ok_or_else(|| {
            ExpandedFailure::Lowering(PlanLoweringError::NotGiven(WrittenText::from(
                input_name.0.to_owned(),
            )))
        })?;
        inputs.push(lower_relation_arg(
            expander,
            caller,
            context,
            &arg.value,
            invocation.origin,
            invocation.span,
        )?);
    }
    let mut values = Vec::with_capacity(fragment.parameters.len());
    for declared in &fragment.parameters {
        let param_name = arg_key_ref(written_parameter_text(&declared.parameter));
        let value = match find_arg(param_name) {
            Some(arg) => {
                lower_constant(&arg.value, &caller.parameters).map_err(ExpandedFailure::Lowering)?
            }
            None => PlanConstant::Absent,
        };
        values.push(value);
    }
    let shareable = context.tables.is_empty() && context.observations.is_empty();
    let instance = FragmentInstance {
        fragment: ModuleId(invocation.name.0.to_owned()),
        inputs,
        values,
    };
    if shareable && let Some(&cached) = expander.instances.get(&instance) {
        return Ok(cached);
    }
    let mut inner_scope = ProgramScope {
        imports: collect_imports(&fragment.imports),
        steps: hashbrown::HashMap::new(),
        parameters: hashbrown::HashMap::new(),
    };
    for (input, &step_num) in fragment.inputs.iter().zip(&instance.inputs) {
        let _prev = inner_scope
            .steps
            .insert(step_binding(written_name_text(&input.name)), step_num);
    }
    for (declared, value) in fragment.parameters.iter().zip(&instance.values) {
        drop(inner_scope.parameters.insert(
            parameter_name(written_parameter_text(&declared.parameter)),
            value.clone(),
        ));
    }
    lower_lets(
        expander,
        &mut inner_scope,
        context,
        &fragment.steps,
        invocation.origin,
    )?;
    let result_name = step_binding(step_spelling_text(&fragment.result.step.0));
    let result_step = lookup_step(&inner_scope, result_name).map_err(ExpandedFailure::Lowering)?;
    if shareable {
        let _prev = expander.instances.insert(instance, result_step);
    }
    Ok(result_step)
}
