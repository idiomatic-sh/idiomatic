//! The `fragment_binding` service: free functions named by verb over what a call binds its fragment's inputs and parameters to.
use super::interface::FragmentBindingServicePort;
use super::types::SuppliedName;
use crate::fragment_binding::types::Bindings;
use crate::fragment_binding::types::BoundArguments;
use crate::fragment_binding::types::CallSite;
use crate::fragment_binding::types::FragmentBindingKey;
use crate::fragment_binding::types::ScalarMatch;
use crate::linking::errors::LinkingError;
use crate::linking::types::{LinkFailure, LinkRefusal};
use crate::operation_shapes::constants as operation_shapes_constants;
use crate::operation_shapes::constants::BOOLEAN_WORDS;
use crate::operation_shapes::types::ArgumentRole;
use crate::operation_shapes::types::ArgumentSlot;
use crate::program::types::FragmentProgram;
use crate::program::types::ParameterDeclaration;
use crate::query_syntax::types::Argument;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Call;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::StepName;
use crate::query_tokens::types::TypeName;
use crate::query_tokens::types::WrittenParameter;
use crate::remapping::types::ParameterCheck;
use crate::ryo_ql_syntax::types::ParameterType;
use instrumentation::Instruments;
use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Bind required relation inputs and scalar parameters for a fragment invocation.
#[derive(Debug)]
pub(super) struct FragmentBindingService<I> {
    /// Instruments supplied by the checker.
    instruments: I,
}
impl<I: Instruments> FragmentBindingService<I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> FragmentBindingServicePort for FragmentBindingService<I> {
    /// Binds a call's named inputs and scalar parameters to a fragment signature.
    fn bind_arguments(
        &self,
        root_parameters: &[ParameterDeclaration],
        site: CallSite<'_>,
        fragment: &FragmentProgram,
        call: &Call,
        preceding: &[StepName],
        inherited: &BoundArguments,
    ) -> Result<BoundArguments, LinkingError> {
        let CallSite { source, trace } = site;
        let point = concat!(module_path!(), stringify!(::bind_arguments)).into();
        self.instruments.measure(point, || {
            let mut given = BTreeMap::new();
            for argument in &call.arguments {
                if given
                    .insert(SuppliedName(argument.name.as_ref()), &argument.value)
                    .is_some()
                {
                    return Err(LinkFailure::from(LinkRefusal {
                        source_id: source,
                        span: call.span,
                        trace,
                        message: format!(
                            "argument `{}` is given more than once",
                            argument.name.as_ref()
                        ),
                    })
                    .0);
                }
            }
            validate_names(source, fragment, call, &given, trace)?;
            let mut inputs = Bindings::default();
            for input in &fragment.inputs {
                let value = given.get(input.name.as_ref()).ok_or_else(|| {
                    LinkFailure::from(LinkRefusal {
                        source_id: source,
                        span: call.span,
                        trace,
                        message: format!("missing relation input `{}`", input.name.as_ref()),
                    })
                    .0
                })?;
                let value = bind_relation_argument(value, &inherited.inputs, preceding);
                if !matches!(
                    value,
                    ArgumentValue::Text(_) | ArgumentValue::Step(_) | ArgumentValue::Word(_)
                ) {
                    return Err(LinkFailure::from(LinkRefusal {
                        source_id: source,
                        span: call.span,
                        trace,
                        message: format!(
                            "relation input `{}` must name a relation or step",
                            input.name.as_ref()
                        ),
                    })
                    .0);
                }
                let _previous_input = inputs
                    .0
                    .insert(FragmentBindingKey(input.name.as_ref().into()), value);
            }
            let mut parameters = Bindings::default();
            for parameter in &fragment.parameters {
                let value = given.get(parameter.parameter.as_ref()).ok_or_else(|| {
                    LinkFailure::from(LinkRefusal {
                        source_id: source,
                        span: call.span,
                        trace,
                        message: format!(
                            "missing scalar parameter `{}`",
                            parameter.parameter.as_ref()
                        ),
                    })
                    .0
                })?;
                let value = substitute_value(value, &inherited.parameters);
                if scalar_matches(&parameter.kind, &value, root_parameters) == ScalarMatch::Differs
                {
                    return Err(LinkFailure::from(LinkRefusal {
                        source_id: source,
                        span: call.span,
                        trace,
                        message: format!(
                            "parameter `{}` has a value of the wrong type",
                            parameter.parameter.as_ref()
                        ),
                    })
                    .0);
                }
                let _previous_parameter = parameters.0.insert(
                    FragmentBindingKey(parameter.parameter.as_ref().into()),
                    value,
                );
            }
            Ok(BoundArguments { inputs, parameters })
        })
    }

    /// Substitutes fragment arguments and resolves relation inputs at a call site using pre-resolved input slots.
    fn remap_call_with_inputs(
        &self,
        input_slots: &[ArgumentSlot],
        call: &mut Call,
        bindings: &BoundArguments,
        preceding: &[StepName],
        site: CallSite<'_>,
        strictness: ParameterCheck,
    ) -> Result<(), LinkingError> {
        let CallSite { source, trace } = site;
        let BoundArguments { inputs, parameters } = bindings;
        if strictness == ParameterCheck::Strict
            && let Some(parameter) = call
                .arguments
                .iter()
                .find_map(|argument| unbound_parameter(&argument.value, parameters))
        {
            return Err(LinkFailure::from(LinkRefusal {
                source_id: source,
                span: call.span,
                trace,
                message: format!(
                    "fragment parameter `${}` is not declared",
                    parameter.as_ref()
                ),
            })
            .0);
        }
        for argument in &mut call.arguments {
            substitute_argument_value(&mut argument.value, parameters);
        }
        for argument in &mut call.arguments {
            let is_input =
                crate::operation_shapes::constants::is_input(input_slots, &argument.name)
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
                return Err(LinkFailure::from(LinkRefusal {
                    source_id: source,
                    span: call.span,
                    trace,
                    message: format!(
                        "relation input `{}` must name a relation or step",
                        argument.name.as_ref()
                    ),
                })
                .0);
            }
        }
        Ok(())
    }
}

/// Resolves a relation argument against inherited bindings and visible preceding steps.
fn bind_relation_argument(
    value: &ArgumentValue,
    inherited: &Bindings,
    preceding: &[StepName],
) -> ArgumentValue {
    match value {
        ArgumentValue::Word(word) => inherited.0.get(word.as_ref()).cloned().unwrap_or_else(|| {
            preceding
                .iter()
                .rev()
                .find(|name| name.0.as_ref() == word.as_ref())
                .map_or_else(|| value.clone(), |name| ArgumentValue::Step(name.clone()))
        }),
        ArgumentValue::Text(_)
        | ArgumentValue::Number(_)
        | ArgumentValue::Step(_)
        | ArgumentValue::Parameter(_)
        | ArgumentValue::List(_)
        | ArgumentValue::Map(_) => substitute_value(value, inherited),
    }
}

/// Checks a fragment scalar argument against its declared parameter type.
fn scalar_matches(
    kind: &TypeName,
    value: &ArgumentValue,
    root_parameters: &[ParameterDeclaration],
) -> ScalarMatch {
    let Some(expected) = operation_shapes_constants::fragment_scalar_kind_named(kind.as_ref())
    else {
        return ScalarMatch::Differs;
    };
    let actual = match value {
        ArgumentValue::Text(_) => Some(ParameterType::Text),
        ArgumentValue::Number(_) => Some(ParameterType::Number),
        ArgumentValue::Word(word) if BOOLEAN_WORDS.contains(&word.as_ref()) => {
            Some(ParameterType::Flag)
        }
        ArgumentValue::Parameter(parameter) => root_parameters
            .iter()
            .find(|declared| declared.parameter.as_ref() == parameter.as_ref())
            .and_then(|declared| {
                operation_shapes_constants::fragment_scalar_kind_named(declared.kind.as_ref())
            }),
        ArgumentValue::Word(_)
        | ArgumentValue::Step(_)
        | ArgumentValue::List(_)
        | ArgumentValue::Map(_) => None,
    };
    if actual == Some(expected) {
        ScalarMatch::Matches
    } else {
        ScalarMatch::Differs
    }
}

/// Recursively substitutes scalar parameters in an argument value.
fn substitute_value(value: &ArgumentValue, bindings: &Bindings) -> ArgumentValue {
    match value {
        ArgumentValue::Parameter(parameter) => bindings
            .0
            .get(parameter.as_ref())
            .cloned()
            .unwrap_or_else(|| value.clone()),
        ArgumentValue::List(values) => ArgumentValue::List(
            values
                .iter()
                .map(|nested_value| substitute_value(nested_value, bindings))
                .collect(),
        ),
        ArgumentValue::Map(arguments) => ArgumentValue::Map(
            arguments
                .iter()
                .map(|argument| Argument {
                    name: argument.name.clone(),
                    value: substitute_value(&argument.value, bindings),
                })
                .collect(),
        ),
        ArgumentValue::Text(_)
        | ArgumentValue::Number(_)
        | ArgumentValue::Word(_)
        | ArgumentValue::Step(_) => value.clone(),
    }
}

/// Replaces an argument with its recursively substituted value.
fn substitute_argument_value(value: &mut ArgumentValue, bindings: &Bindings) {
    *value = substitute_value(value, bindings);
}

/// The first parameter reference in a call value that has no local fragment binding.
/// Finds the first parameter reference absent from the current fragment's declarations.
fn unbound_parameter<'a>(
    value: &'a ArgumentValue,
    bindings: &Bindings,
) -> Option<&'a WrittenParameter> {
    match value {
        ArgumentValue::Parameter(parameter) => {
            (!bindings.0.contains_key(parameter.as_ref())).then_some(parameter)
        }
        ArgumentValue::List(values) => values
            .iter()
            .find_map(|nested_value| unbound_parameter(nested_value, bindings)),
        ArgumentValue::Map(arguments) => arguments
            .iter()
            .find_map(|argument| unbound_parameter(&argument.value, bindings)),
        ArgumentValue::Text(_)
        | ArgumentValue::Number(_)
        | ArgumentValue::Word(_)
        | ArgumentValue::Step(_) => None,
    }
}

/// Reject names not declared by the called fragment.
fn validate_names(
    source: &QuerySourceId,
    fragment: &FragmentProgram,
    call: &Call,
    given: &BTreeMap<SuppliedName<'_>, &ArgumentValue>,
    trace: &[QueryTraceSite],
) -> Result<(), LinkingError> {
    let expected = fragment
        .inputs
        .iter()
        .map(|input| input.name.as_ref())
        .chain(
            fragment
                .parameters
                .iter()
                .map(|parameter| parameter.parameter.as_ref()),
        )
        .collect::<BTreeSet<_>>();
    if let Some(unexpected) = given.keys().find(|name| !expected.contains(name.0)) {
        return Err(LinkFailure::from(LinkRefusal {
            source_id: source,
            span: call.span,
            trace,
            message: format!(
                "fragment has no input or parameter named `{}`",
                unexpected.0
            ),
        })
        .0);
    }
    Ok(())
}

impl Borrow<str> for FragmentBindingKey {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for SuppliedName<'_> {
    fn borrow(&self) -> &str {
        self.0
    }
}
