//! Pure front-validation helpers that check step references, parameters, observations, and non-catalog relation declarations.

use super::errors::{ValidationError, attributed};
use super::types::Known;
use crate::operation_shapes::constants::slot_name;
use crate::operation_shapes::types::OperationShape;
use crate::program::service::{identity_of, spelling};
use crate::program::types::{ParameterDeclaration, WrittenProgram};
use crate::query_syntax::types::{ArgumentValue, Call, Condition, Filter, WrittenOperand};
use crate::query_tokens::types::{Attribution, Linking, QuerySpan, QueryView, StepName};
use instrumentation::Instruments;
use std::collections::BTreeSet;

/// Whether a relation name was already resolved by named, hosted, or observation declarations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DeclaredRelationStatus {
    /// Found among named schemas, hosted relations, or bound observation inputs.
    Declared,
    /// Must be looked up in the built-in catalog.
    NeedsCatalog,
}

/// Project validation errors into public checker diagnostics.
pub(crate) fn validation_error(error: ValidationError) -> crate::check::errors::CheckError {
    use crate::check::errors::CheckError;
    match error {
        ValidationError::Located { origin, error } => CheckError::Located {
            origin,
            error: Box::new(validation_error(*error)),
        },
        ValidationError::UnknownRelation { name, span } => {
            CheckError::UnknownRelation { name, span }
        }
        ValidationError::JoinNeedsColumns { span }
        | ValidationError::BlankObservation { span }
        | ValidationError::UnknownStep { span, .. }
        | ValidationError::MissingArgument { span, .. }
        | ValidationError::UnknownParameter { span, .. }
        | ValidationError::UnknownOperation { span, .. }
        | ValidationError::DuplicateObservation { span, .. }
        | ValidationError::DuplicateStep { span, .. }
        | ValidationError::IncompatibleNamed { span, .. } => CheckError::Invalid {
            span,
            message: error.to_string().into(),
        },
    }
}

/// Resolve every parameter declaration of a linked program into a typed `PlanParameter`.
pub(crate) fn resolve_parameters(
    parameters: &[ParameterDeclaration],
) -> Result<Vec<crate::check::types::PlanParameter>, crate::check::errors::CheckError> {
    parameters
        .iter()
        .map(|decl| {
            crate::operation_shapes::constants::parameter_kind_named(spelling(&decl.kind))
                .map(|kind| crate::check::types::PlanParameter {
                    name: spelling(&decl.parameter).to_owned().into(),
                    kind,
                })
                .ok_or_else(|| crate::check::errors::CheckError::Invalid {
                    span: decl.span,
                    message: format!("no parameter type `{}`", spelling(&decl.kind)).into(),
                })
        })
        .collect()
}

/// Checks whether a step reference resolves to an earlier step or declared observation input.
pub(crate) fn check_step_reference(
    text: &StepName,
    span: QuerySpan,
    known: &Known<'_>,
) -> Result<(), ValidationError> {
    let exists = match identity_of(text.1) {
        Some(identity) => known
            .steps
            .iter()
            .any(|step| identity_of(step.1) == Some(identity)),
        None if known
            .observations
            .iter()
            .any(|bound| spelling(&bound.name) == spelling(&text.0)) =>
        {
            true
        }
        None if known.linking == Linking::Linked => false,
        None => known.steps.iter().any(|step| step.0 == text.0),
    };
    if exists {
        Ok(())
    } else {
        Err(ValidationError::UnknownStep {
            name: text.0.clone(),
            span,
        })
    }
}

/// Checks whether `text` matches a named relation schema, hosted relation, or observation input.
pub(crate) fn check_declared_relation(
    text: QueryView<'_>,
    known: &Known<'_>,
) -> Result<DeclaredRelationStatus, ValidationError> {
    let mut declarations = known
        .named
        .iter()
        .filter(|schema| schema.name.as_ref() == <&str>::from(text));
    if let Some(first) = declarations.next() {
        if declarations.any(|schema| schema.columns != first.columns) {
            return Err(ValidationError::IncompatibleNamed {
                name: <&str>::from(text).to_owned().into(),
                span: known.span,
            });
        }
        return Ok(DeclaredRelationStatus::Declared);
    }
    if known
        .hosted
        .iter()
        .any(|host| host.name.as_ref() == <&str>::from(text))
        || known
            .observations
            .iter()
            .any(|bound| spelling(&bound.name) == <&str>::from(text))
    {
        return Ok(DeclaredRelationStatus::Declared);
    }
    Ok(DeclaredRelationStatus::NeedsCatalog)
}

/// Checks non-relation input arguments of a call (`Word` and `Step`).
pub(crate) fn check_call_step_argument(
    value: &ArgumentValue,
    span: QuerySpan,
    known: &Known<'_>,
) -> Result<(), ValidationError> {
    match value {
        ArgumentValue::Word(text)
            if known
                .observations
                .iter()
                .any(|bound| spelling(&bound.name) == spelling(text)) =>
        {
            Ok(())
        }
        ArgumentValue::Word(text) if known.linking == Linking::Unlinked => {
            check_step(QueryView::from(spelling(text)), span, known)
        }
        ArgumentValue::Word(text) => Err(ValidationError::UnknownStep {
            name: spelling(text).to_owned().into(),
            span,
        }),
        ArgumentValue::Step(step) => {
            let visible = match identity_of(step.1) {
                Some(identity) => known
                    .steps
                    .iter()
                    .any(|existing| identity_of(existing.1) == Some(identity)),
                None => known
                    .observations
                    .iter()
                    .any(|bound| spelling(&bound.name) == spelling(&step.0)),
            };
            if visible {
                Ok(())
            } else {
                Err(ValidationError::UnknownStep {
                    name: step.0.clone(),
                    span,
                })
            }
        }
        ArgumentValue::Text(_)
        | ArgumentValue::Number(_)
        | ArgumentValue::Parameter(_)
        | ArgumentValue::List(_)
        | ArgumentValue::Map(_) => Ok(()),
    }
}

/// Checks that every required slot in `shape` is present on `call`.
pub(crate) fn check_required_arguments(
    call: &Call,
    shape: &OperationShape,
) -> Result<(), ValidationError> {
    for required in shape.inputs.iter().chain(shape.required) {
        let given = call
            .arguments
            .iter()
            .any(|argument| spelling(&argument.name) == slot_name(*required));
        if !given {
            return Err(ValidationError::MissingArgument {
                operation: call.name.clone(),
                argument: *required,
                span: call.span,
            });
        }
    }
    Ok(())
}

/// Check exported observations and the emitted step after validating the program.
#[derive(Debug)]
pub(crate) struct OutputValidation<'i, I> {
    /// Instruments supplied by the checker.
    instruments: &'i I,
}
impl<'i, I: Instruments> OutputValidation<'i, I> {
    /// Bind the checker instrumentation before any query is admitted.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
    /// Checks exported observations and the emit step after all `let` steps have been validated.
    pub(crate) fn check_program_outputs(
        &self,
        program: &WrittenProgram,
        known: &Known<'_>,
    ) -> Result<(), ValidationError> {
        let point = concat!(module_path!(), stringify!(::check_program_outputs)).into();
        self.instruments.measure(point, || {
            let mut exports = BTreeSet::new();
            for output in &program.observations {
                let error = if spelling(&output.name).trim().is_empty() {
                    Some(ValidationError::BlankObservation { span: output.span })
                } else if !exports.insert(&output.name) {
                    Some(ValidationError::DuplicateObservation {
                        name: output.name.clone(),
                        span: output.span,
                    })
                } else if !known.steps.contains(&&output.step) {
                    Some(ValidationError::UnknownStep {
                        name: output.step.0.clone(),
                        span: output.span,
                    })
                } else {
                    None
                };
                if let Some(error) = error {
                    return Err(attributed(
                        error,
                        match &output.origin {
                            Attribution::Located(site) => Some(site),
                            Attribution::Unlocated => None,
                        },
                    ));
                }
            }
            if !known.steps.contains(&&program.emit.step) {
                let error = ValidationError::UnknownStep {
                    name: program.emit.step.0.clone(),
                    span: program.emit.span,
                };
                return Err(attributed(
                    error,
                    match &program.emit_origin {
                        Attribution::Located(site) => Some(site),
                        Attribution::Unlocated => None,
                    },
                ));
            }
            Ok(())
        })
    }
}

/// That each parameter the tests of `conditions` read, however deep in an `or`, is declared.
pub(crate) fn check_conditions(
    conditions: &[Condition],
    parameters: &[ParameterDeclaration],
) -> Result<(), ValidationError> {
    for condition in conditions {
        match condition {
            Condition::Test(filter) => check_filter(filter, parameters)?,
            Condition::Any(alternatives) => {
                for alternative in alternatives {
                    check_conditions(alternative, parameters)?;
                }
            }
            Condition::Not(negated) => check_conditions(negated, parameters)?,
        }
    }
    Ok(())
}

/// That the step `text` reads is one the program has declared before it.
pub(crate) fn check_step(
    text: QueryView<'_>,
    span: QuerySpan,
    known: &Known<'_>,
) -> Result<(), ValidationError> {
    if known
        .steps
        .iter()
        .any(|step| spelling(&step.0) == <&str>::from(text))
        || known
            .observations
            .iter()
            .any(|bound| spelling(&bound.name) == <&str>::from(text))
    {
        return Ok(());
    }
    Err(ValidationError::UnknownStep {
        name: <&str>::from(text).to_owned().into(),
        span,
    })
}

/// Every parameter an argument reads, however deep in a list or a map, was declared.
pub(crate) fn check_value(
    value: &ArgumentValue,
    parameters: &[ParameterDeclaration],
    call: &Call,
) -> Result<(), ValidationError> {
    match value {
        ArgumentValue::Parameter(name) => {
            check_parameter(QueryView::from(spelling(name)), call.span, parameters)
        }
        ArgumentValue::List(values) => values
            .iter()
            .try_for_each(|inner| check_value(inner, parameters, call)),
        ArgumentValue::Map(arguments) => arguments
            .iter()
            .try_for_each(|argument| check_value(&argument.value, parameters, call)),
        ArgumentValue::Text(_)
        | ArgumentValue::Number(_)
        | ArgumentValue::Word(_)
        | ArgumentValue::Step(_) => Ok(()),
    }
}

/// That the parameter `name` is one the program declares.
fn check_parameter(
    name: QueryView<'_>,
    span: QuerySpan,
    parameters: &[ParameterDeclaration],
) -> Result<(), ValidationError> {
    if parameters
        .iter()
        .any(|parameter| spelling(&parameter.parameter) == <&str>::from(name))
    {
        return Ok(());
    }
    Err(ValidationError::UnknownParameter {
        name: <&str>::from(name).to_owned().into(),
        span,
    })
}

/// That each parameter the two operands of `filter` read is declared.
fn check_filter(
    filter: &Filter,
    parameters: &[ParameterDeclaration],
) -> Result<(), ValidationError> {
    for operand in [&filter.left, &filter.right] {
        check_operand(operand, filter.span, parameters)?;
    }
    Ok(())
}

/// That each parameter an operand reads, itself or through the arguments of its function, is declared.
fn check_operand(
    operand: &WrittenOperand,
    span: QuerySpan,
    parameters: &[ParameterDeclaration],
) -> Result<(), ValidationError> {
    match operand {
        WrittenOperand::Parameter(name) => {
            check_parameter(QueryView::from(spelling(name)), span, parameters)
        }
        WrittenOperand::Function(applied) => {
            for argument in &applied.arguments {
                check_operand(argument, span, parameters)?;
            }
            Ok(())
        }
        WrittenOperand::Column(_) | WrittenOperand::Text(_) | WrittenOperand::Number(_) => Ok(()),
    }
}
