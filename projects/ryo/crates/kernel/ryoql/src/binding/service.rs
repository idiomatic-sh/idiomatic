//! The `binding` service: free functions named by verb over what a call binds its fragment's inputs and parameters to.

use super::types::{Bindings, BoundArguments, FragmentBindingKey, ScalarMatch};
use crate::linking::errors::LinkingError;
use crate::linking::service::located;
use crate::operation_shapes::constants::BOOLEAN_WORDS;
use crate::operation_shapes::constants::fragment_scalar_kind_named;
use crate::program::types::FragmentProgram;
use crate::query_syntax::types::Argument;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Call;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryTraceSite;
use crate::query_tokens::types::StepName;
use crate::ryo_ql_syntax::types::ParameterType;
use instrumentation::Instruments;

use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Bind required relation inputs and scalar parameters for a fragment invocation.
#[derive(Debug)]
pub(crate) struct ArgumentBinder<'i, I> {
    /// Instruments supplied by the checker.
    instruments: &'i I,
    /// Parameter declarations visible at the root of this expansion.
    root_parameters: &'i [crate::program::types::ParameterDeclaration],
}
impl<'i, I: Instruments> ArgumentBinder<'i, I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(crate) const fn new(
        instruments: &'i I,
        root_parameters: &'i [crate::program::types::ParameterDeclaration],
    ) -> Self {
        Self {
            instruments,
            root_parameters,
        }
    }
    /// Binds a call's named inputs and scalar parameters to a fragment signature.
    pub(crate) fn bind_arguments(
        &self,
        source: &QuerySourceId,
        fragment: &FragmentProgram,
        call: &Call,
        preceding: &[StepName],
        inherited: &BoundArguments,
        trace: &[QueryTraceSite],
    ) -> Result<BoundArguments, LinkingError> {
        let point = concat!(module_path!(), stringify!(::bind_arguments)).into();
        self.instruments.measure(point, || {
            let mut given = BTreeMap::new();
            for argument in &call.arguments {
                if given
                    .insert(
                        super::types::SuppliedName(crate::program::service::spelling(
                            &argument.name,
                        )),
                        &argument.value,
                    )
                    .is_some()
                {
                    return Err(located(
                        source,
                        call.span,
                        trace,
                        format!(
                            "argument `{}` is given more than once",
                            crate::program::service::spelling(&argument.name)
                        ),
                    ));
                }
            }
            validate_names(source, fragment, call, &given, trace)?;
            let mut inputs = Bindings::default();
            for input in &fragment.inputs {
                let value = given
                    .get(crate::program::service::spelling(&input.name))
                    .ok_or_else(|| {
                        located(
                            source,
                            call.span,
                            trace,
                            format!(
                                "missing relation input `{}`",
                                crate::program::service::spelling(&input.name)
                            ),
                        )
                    })?;
                let value = bind_relation_argument(value, &inherited.inputs, preceding);
                if !matches!(
                    value,
                    ArgumentValue::Text(_) | ArgumentValue::Step(_) | ArgumentValue::Word(_)
                ) {
                    return Err(located(
                        source,
                        call.span,
                        trace,
                        format!(
                            "relation input `{}` must name a relation or step",
                            crate::program::service::spelling(&input.name)
                        ),
                    ));
                }
                let _previous_input = inputs.0.insert(
                    FragmentBindingKey(crate::program::service::spelling(&input.name).into()),
                    value,
                );
            }
            let mut parameters = Bindings::default();
            for parameter in &fragment.parameters {
                let value = given
                    .get(crate::program::service::spelling(&parameter.parameter))
                    .ok_or_else(|| {
                        located(
                            source,
                            call.span,
                            trace,
                            format!(
                                "missing scalar parameter `{}`",
                                crate::program::service::spelling(&parameter.parameter)
                            ),
                        )
                    })?;
                let value = substitute_value(value, &inherited.parameters);
                if scalar_matches(&parameter.kind, &value, self.root_parameters)
                    == ScalarMatch::Differs
                {
                    return Err(located(
                        source,
                        call.span,
                        trace,
                        format!(
                            "parameter `{}` has a value of the wrong type",
                            crate::program::service::spelling(&parameter.parameter)
                        ),
                    ));
                }
                let _previous_parameter = parameters.0.insert(
                    FragmentBindingKey(
                        crate::program::service::spelling(&parameter.parameter).into(),
                    ),
                    value,
                );
            }
            Ok(BoundArguments { inputs, parameters })
        })
    }
}

/// Resolves a relation argument against inherited bindings and visible preceding steps.
pub(crate) fn bind_relation_argument(
    value: &ArgumentValue,
    inherited: &Bindings,
    preceding: &[StepName],
) -> ArgumentValue {
    match value {
        ArgumentValue::Word(word) => inherited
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
pub(crate) fn scalar_matches(
    kind: &crate::ryo_ql_syntax::types::TypeName,
    value: &ArgumentValue,
    root_parameters: &[crate::program::types::ParameterDeclaration],
) -> ScalarMatch {
    let Some(expected) = fragment_scalar_kind_named(crate::program::service::spelling(kind)) else {
        return ScalarMatch::Differs;
    };
    let actual = match value {
        ArgumentValue::Text(_) => Some(ParameterType::Text),
        ArgumentValue::Number(_) => Some(ParameterType::Number),
        ArgumentValue::Word(word)
            if BOOLEAN_WORDS.contains(&crate::program::service::spelling(word)) =>
        {
            Some(ParameterType::Flag)
        }
        ArgumentValue::Parameter(parameter) => root_parameters
            .iter()
            .find(|declared| {
                crate::program::service::spelling(&declared.parameter)
                    == crate::program::service::spelling(parameter)
            })
            .and_then(|declared| {
                fragment_scalar_kind_named(crate::program::service::spelling(&declared.kind))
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
pub(crate) fn substitute_value(value: &ArgumentValue, bindings: &Bindings) -> ArgumentValue {
    match value {
        ArgumentValue::Parameter(parameter) => bindings
            .0
            .get(crate::program::service::spelling(parameter))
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
pub(crate) fn substitute_argument_value(value: &mut ArgumentValue, bindings: &Bindings) {
    *value = substitute_value(value, bindings);
}

/// The first parameter reference in a call value that has no local fragment binding.
/// Finds the first parameter reference absent from the current fragment's declarations.
pub(crate) fn unbound_parameter<'a>(
    value: &'a ArgumentValue,
    bindings: &Bindings,
) -> Option<&'a crate::ryo_ql_syntax::types::WrittenParameter> {
    match value {
        ArgumentValue::Parameter(parameter) => (!bindings
            .0
            .contains_key(crate::program::service::spelling(parameter)))
        .then_some(parameter),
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
    given: &BTreeMap<super::types::SuppliedName<'_>, &ArgumentValue>,
    trace: &[QueryTraceSite],
) -> Result<(), LinkingError> {
    let expected = fragment
        .inputs
        .iter()
        .map(|input| crate::program::service::spelling(&input.name))
        .chain(
            fragment
                .parameters
                .iter()
                .map(|parameter| crate::program::service::spelling(&parameter.parameter)),
        )
        .collect::<BTreeSet<_>>();
    if let Some(unexpected) = given.keys().find(|name| !expected.contains(name.0)) {
        return Err(located(
            source,
            call.span,
            trace,
            format!(
                "fragment has no input or parameter named `{}`",
                unexpected.0
            ),
        ));
    }
    Ok(())
}

impl std::borrow::Borrow<str> for FragmentBindingKey {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl std::borrow::Borrow<str> for super::types::SuppliedName<'_> {
    fn borrow(&self) -> &str {
        self.0
    }
}
