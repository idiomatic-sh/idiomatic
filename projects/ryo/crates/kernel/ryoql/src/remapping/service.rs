//! The `remapping` service: free functions named by verb over the rewriting of a fragment step's identities, inputs and parameters at a call site.
use super::interface::RemappingServicePort;
use crate::fragment_binding::types::Bindings;
use crate::fragment_binding::types::FragmentBindingKey;
use crate::linking::errors::LinkFault;
use crate::linking::errors::LinkingError;
use crate::linking::types::{LinkFailure, LinkRefusal};
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Condition;
use crate::query_syntax::types::Filter;
use crate::query_syntax::types::Joining;
use crate::query_syntax::types::Select;
use crate::query_syntax::types::SourceReference;
use crate::query_syntax::types::WrittenApplied;
use crate::query_syntax::types::WrittenOperand;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::StepIdentified;
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::StepName;
use crate::query_tokens::types::StepSpelling;
use crate::query_tokens::types::WrittenRelation;
use instrumentation::Instruments;
use std::collections::BTreeMap;

/// Resolve relation and step inputs and substitute bound filter parameters.
#[derive(Debug)]
pub(super) struct RemappingService<I> {
    /// Instruments supplied by the checker.
    instruments: I,
}
impl<I: Instruments> RemappingService<I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> RemappingServicePort for RemappingService<I> {
    /// Rewrites step and relation sources in a select to their caller bindings.
    fn remap_select(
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
fn remap_condition(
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
fn remap_filter(
    filter: &mut Filter,
    parameters: &Bindings,
    source: &QuerySourceId,
    trace: &[QueryTraceSite],
) -> Result<(), LinkingError> {
    remap_operand(&mut filter.left, parameters, filter.span, source, trace)?;
    remap_operand(&mut filter.right, parameters, filter.span, source, trace)
}

/// Rewrites a parameter operand using the current fragment bindings.
fn remap_operand(
    operand: &mut WrittenOperand,
    parameters: &Bindings,
    span: QuerySpan,
    source: &QuerySourceId,
    trace: &[QueryTraceSite],
) -> Result<(), LinkingError> {
    match operand {
        WrittenOperand::Parameter(parameter) => {
            let value = parameters.0.get(parameter.as_ref()).ok_or_else(|| {
                LinkFailure::from(LinkRefusal {
                    source_id: source,
                    span,
                    trace,
                    message: format!("fragment parameter `${}` was not bound", parameter.as_ref()),
                })
                .0
            })?;
            *operand = match value {
                ArgumentValue::Text(value) => WrittenOperand::Text(value.clone()),
                ArgumentValue::Number(value) => WrittenOperand::Number(*value),
                ArgumentValue::Parameter(value) => WrittenOperand::Parameter(value.clone()),
                ArgumentValue::Word(_)
                | ArgumentValue::Step(_)
                | ArgumentValue::List(_)
                | ArgumentValue::Map(_) => {
                    return Err(LinkFailure::from(LinkRefusal {
                        source_id: source,
                        span,
                        trace,
                        message: LinkFault::InvalidFilterParameter,
                    })
                    .0);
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
