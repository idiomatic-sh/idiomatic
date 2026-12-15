//! The `remapping` service: free functions named by verb over the rewriting of a fragment step's identities, inputs and parameters at a call site.

use super::types::ParameterCheck;
use crate::binding::service::substitute_argument_value;
use crate::binding::service::unbound_parameter;
use crate::binding::types::Bindings;
use crate::linking::errors::LinkingError;
use crate::linking::service::located;
use crate::operation_shapes::types::ArgumentSlot;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Call;
use crate::query_syntax::types::Condition;
use crate::query_syntax::types::Filter;
use crate::query_syntax::types::Select;
use crate::query_syntax::types::SourceReference;
use crate::query_syntax::types::WrittenApplied;
use crate::query_syntax::types::WrittenOperand;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::StepName;
use instrumentation::Instruments;

use std::collections::BTreeMap;

/// Substitutes fragment arguments and resolves relation inputs at a call site using pre-resolved input slots.
pub(crate) fn remap_call_with_inputs(
    input_slots: &[ArgumentSlot],
    call: &mut Call,
    bindings: &crate::binding::types::BoundArguments,
    preceding: &[StepName],
    source: &QuerySourceId,
    trace: &[QueryTraceSite],
    strictness: ParameterCheck,
) -> Result<(), LinkingError> {
    let crate::binding::types::BoundArguments { inputs, parameters } = bindings;
    if strictness == ParameterCheck::Strict
        && let Some(parameter) = call
            .arguments
            .iter()
            .find_map(|argument| unbound_parameter(&argument.value, parameters))
    {
        return Err(located(
            source,
            call.span,
            trace,
            format!(
                "fragment parameter `${}` is not declared",
                crate::program::service::spelling(parameter)
            ),
        ));
    }
    for argument in &mut call.arguments {
        substitute_argument_value(&mut argument.value, parameters);
    }
    for argument in &mut call.arguments {
        let is_input = crate::operation_shapes::service::is_input(input_slots, &argument.name)
            == crate::operation_shapes::types::ArgumentRole::Input;
        if !is_input {
            continue;
        }
        if let ArgumentValue::Word(word) = &argument.value {
            argument.value = inputs
                .0
                .get(crate::program::service::spelling(word))
                .cloned()
                .unwrap_or_else(|| {
                    preceding
                        .iter()
                        .rev()
                        .find(|name| {
                            crate::program::service::spelling(&name.0)
                                == crate::program::service::spelling(word)
                        })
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
            return Err(located(
                source,
                call.span,
                trace,
                format!(
                    "relation input `{}` must name a relation or step",
                    crate::program::service::spelling(&argument.name)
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
                crate::query_syntax::types::Joining::Alone => None,
                crate::query_syntax::types::Joining::Joined(join) => Some(&mut join.source),
            }) {
                let SourceReference::Step(reference) = &query_source.reference else {
                    continue;
                };
                let replacement = if let Some(identity) =
                    crate::program::service::identity_of(reference.1)
                {
                    identities.get(&identity).copied().map(|identity| {
                        SourceReference::Step(StepName(
                            reference.0.clone(),
                            crate::query_tokens::types::StepIdentified::Assigned(identity),
                        ))
                    })
                } else {
                    let key = crate::binding::types::FragmentBindingKey(
                        crate::program::service::spelling(&reference.0).into(),
                    );
                    inputs
                        .0
                        .get(&key)
                        .and_then(|input| match input {
                            ArgumentValue::Text(name) => {
                                Some(SourceReference::Relation(crate::program::service::owned::<
                                    crate::ryo_ql_syntax::types::WrittenRelation,
                                >(
                                    crate::program::service::spelling(name).into(),
                                )))
                            }
                            ArgumentValue::Step(step) => Some(SourceReference::Step(step.clone())),
                            ArgumentValue::Word(word) => Some(SourceReference::Step(StepName(
                                crate::program::service::owned::<
                                    crate::ryo_ql_syntax::types::StepSpelling,
                                >(
                                    crate::program::service::spelling(word).into()
                                ),
                                crate::query_tokens::types::StepIdentified::Unassigned,
                            ))),
                            ArgumentValue::Number(_)
                            | ArgumentValue::Parameter(_)
                            | ArgumentValue::List(_)
                            | ArgumentValue::Map(_) => None,
                        })
                        .or_else(|| match parameters.0.get(&key) {
                            Some(ArgumentValue::Text(name)) => {
                                Some(SourceReference::Relation(crate::program::service::owned::<
                                    crate::ryo_ql_syntax::types::WrittenRelation,
                                >(
                                    crate::program::service::spelling(name).into(),
                                )))
                            }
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
            let value = parameters
                .0
                .get(crate::program::service::spelling(parameter))
                .ok_or_else(|| {
                    located(
                        source,
                        span,
                        trace,
                        format!(
                            "fragment parameter `${}` was not bound",
                            crate::program::service::spelling(parameter)
                        ),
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
                    return Err(located(
                        source,
                        span,
                        trace,
                        crate::linking::errors::LinkFault::InvalidFilterParameter,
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
