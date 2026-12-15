//! The `remapping` service: free functions named by verb over the rewriting of a fragment step's identities, inputs and parameters at a call site.
use super::types::ParameterCheck;
use crate::binding::service as binding;
use crate::binding::types::{Bindings, BoundArguments, FragmentBindingKey};
use crate::linking::errors::{LinkFault, LinkingError};
use crate::linking::service as linking;
use crate::operation_shapes::types::{ArgumentRole, ArgumentSlot};
use crate::query_syntax::types::{
    ArgumentValue, Call, Condition, Filter, Joining, Select, SourceReference, WrittenApplied,
    WrittenOperand,
};
use crate::query_tokens::types::{
    QuerySourceId, QuerySpan, QueryTraceSite, StepIdentified, StepIdentity, StepName,
};
use crate::ryo_ql_syntax::types::{StepSpelling, WrittenRelation};
use instrumentation::Instruments;
use std::collections::BTreeMap;

/// Substitutes fragment arguments and resolves relation inputs at a call site using pre-resolved input slots.
pub(crate) fn remap_call_with_inputs(
    input_slots: &[ArgumentSlot],
    call: &mut Call,
    bindings: &BoundArguments,
    preceding: &[StepName],
    source: &QuerySourceId,
    trace: &[QueryTraceSite],
    strictness: ParameterCheck,
) -> Result<(), LinkingError> {
    let BoundArguments { inputs, parameters } = bindings;
    if strictness == ParameterCheck::Strict
        && let Some(parameter) = call
            .arguments
            .iter()
            .find_map(|argument| binding::unbound_parameter(&argument.value, parameters))
    {
        return Err(linking::located(
            source,
            call.span,
            trace,
            format!(
                "fragment parameter `${}` is not declared",
                parameter.as_ref()
            ),
        ));
    }
    for argument in &mut call.arguments {
        binding::substitute_argument_value(&mut argument.value, parameters);
    }
    for argument in &mut call.arguments {
        let is_input = crate::operation_shapes::service::is_input(input_slots, &argument.name)
            == ArgumentRole::Input;
        if !is_input {
            continue;
        }
        if let ArgumentValue::Word(word) = &argument.value {
            argument.value = inputs.0.get(word.as_ref()).cloned().unwrap_or_else(|| {
                preceding
                    .iter()
                    .rev()
                    .find(|name| name.0.as_ref() == word.as_ref())
                    .map_or_else(
                        || argument.value.clone(),
                        |name| ArgumentValue::Step(name.clone()),
                    )
            });
        }
        if !matches!(
            argument.value,
            ArgumentValue::Text(_) | ArgumentValue::Step(_) | ArgumentValue::Word(_)
        ) {
            return Err(linking::located(
                source,
                call.span,
                trace,
                format!(
                    "relation input `{}` must name a relation or step",
                    argument.name.as_ref()
                ),
            ));
        }
    }
    Ok(())
}

/// Resolve relation and step inputs and substitute bound filter parameters.
#[derive(Debug)]
pub(crate) struct SelectRemap<'i, I> {
    /// Instruments supplied by the checker.
    instruments: &'i I,
}
impl<'i, I: Instruments> SelectRemap<'i, I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
    /// Rewrites step and relation sources in a select to their caller bindings.
    pub(crate) fn remap_select(
        &self,
        select: &mut Select,
        identities: &BTreeMap<StepIdentity, StepIdentity>,
        inputs: &Bindings,
        parameters: &Bindings,
        source: &QuerySourceId,
        trace: &[QueryTraceSite],
    ) -> Result<(), LinkingError> {
        let point = concat!(module_path!(), stringify!(::remap_select)).into();
        self.instruments.measure(point, || {
            for query_source in std::iter::once(&mut select.from).chain(match &mut select.join {
                Joining::Alone => None,
                Joining::Joined(join) => Some(&mut join.source),
            }) {
                let SourceReference::Step(reference) = &query_source.reference else {
                    continue;
                };
                let replacement = if let StepIdentified::Assigned(identity) = reference.1 {
                    identities.get(&identity).copied().map(|identity| {
                        SourceReference::Step(StepName(
                            reference.0.clone(),
                            StepIdentified::Assigned(identity),
                        ))
                    })
                } else {
                    let key = FragmentBindingKey(reference.0.as_ref().into());
                    inputs
                        .0
                        .get(&key)
                        .and_then(|input| match input {
                            ArgumentValue::Text(name) => Some(SourceReference::Relation(
                                WrittenRelation(name.as_ref().into()),
                            )),
                            ArgumentValue::Step(step) => Some(SourceReference::Step(step.clone())),
                            ArgumentValue::Word(word) => Some(SourceReference::Step(StepName(
                                StepSpelling(word.as_ref().into()),
                                StepIdentified::Unassigned,
                            ))),
                            ArgumentValue::Number(_)
                            | ArgumentValue::Parameter(_)
                            | ArgumentValue::List(_)
                            | ArgumentValue::Map(_) => None,
                        })
                        .or_else(|| match parameters.0.get(&key) {
                            Some(ArgumentValue::Text(name)) => Some(SourceReference::Relation(
                                WrittenRelation(name.as_ref().into()),
                            )),
                            _ => None,
                        })
                };
                if let Some(replacement) = replacement {
                    query_source.reference = replacement;
                }
            }
            for condition in &mut select.filters {
                remap_condition(condition, parameters, source, trace)?;
            }
            Ok(())
        })
    }
}

/// Rewrites parameters through a nested boolean condition.
pub(crate) fn remap_condition(
    condition: &mut Condition,
    parameters: &Bindings,
    source: &QuerySourceId,
    trace: &[QueryTraceSite],
) -> Result<(), LinkingError> {
    match condition {
        Condition::Test(filter) => remap_filter(filter, parameters, source, trace),
        Condition::Any(alternatives) => {
            for alternative in alternatives {
                for nested_condition in alternative {
                    remap_condition(nested_condition, parameters, source, trace)?;
                }
            }
            Ok(())
        }
        Condition::Not(negated) => {
            for nested_condition in negated {
                remap_condition(nested_condition, parameters, source, trace)?;
            }
            Ok(())
        }
    }
}

/// Rewrites both operands in one filter.
pub(crate) fn remap_filter(
    filter: &mut Filter,
    parameters: &Bindings,
    source: &QuerySourceId,
    trace: &[QueryTraceSite],
) -> Result<(), LinkingError> {
    remap_operand(&mut filter.left, parameters, filter.span, source, trace)?;
    remap_operand(&mut filter.right, parameters, filter.span, source, trace)
}

/// Rewrites a parameter operand using the current fragment bindings.
pub(crate) fn remap_operand(
    operand: &mut WrittenOperand,
    parameters: &Bindings,
    span: QuerySpan,
    source: &QuerySourceId,
    trace: &[QueryTraceSite],
) -> Result<(), LinkingError> {
    match operand {
        WrittenOperand::Parameter(parameter) => {
            let value = parameters.0.get(parameter.as_ref()).ok_or_else(|| {
                linking::located(
                    source,
                    span,
                    trace,
                    format!("fragment parameter `${}` was not bound", parameter.as_ref()),
                )
            })?;
            *operand = match value {
                ArgumentValue::Text(value) => WrittenOperand::Text(value.clone()),
                ArgumentValue::Number(value) => WrittenOperand::Number(*value),
                ArgumentValue::Parameter(value) => WrittenOperand::Parameter(value.clone()),
                ArgumentValue::Word(_)
                | ArgumentValue::Step(_)
                | ArgumentValue::List(_)
                | ArgumentValue::Map(_) => {
                    return Err(linking::located(
                        source,
                        span,
                        trace,
                        LinkFault::InvalidFilterParameter,
                    ));
                }
            };
        }
        WrittenOperand::Function(WrittenApplied { arguments, .. }) => {
            for argument in arguments {
                remap_operand(argument, parameters, span, source, trace)?;
            }
        }
        WrittenOperand::Column(_) | WrittenOperand::Text(_) | WrittenOperand::Number(_) => {}
    }
    Ok(())
}
