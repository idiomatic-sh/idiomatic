//! Check step references, parameters, observations, and non-catalog relation declarations.

use super::errors::{ValidationError, attributed};
use super::interface::Validation;
use super::types::{DeclaredRelationStatus, Known};
use crate::check::types::{BoundObservationInput, PlanParameter, QueryRequest};
use crate::operation_shapes::constants::slot_name;
use crate::operation_shapes::{
    service::{is_input, shape_for},
    types::{ArgumentRole, OperationShape},
};
use crate::parse::types::RyoqlPoint;
use crate::program::service::spelling;
use crate::program::types::{ParameterDeclaration, WrittenProgram};
use crate::query_syntax::types::{
    ArgumentValue, Call, Columns, Condition, Expression, Filter, Joining, QuerySource, Select,
    SourceReference, WrittenOperand,
};
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::{Attribution, Linking, QuerySpan, QueryView, StepName};
use instrumentation::Instruments;
use ryo_operators::{OperatorCatalog, OperatorLookup};
use ryo_relations::{
    catalog::interface::Catalog, catalog::types::RelationLookup, description::types::HostedRelation,
};
use std::collections::BTreeSet;
/// Project validation errors into public checker diagnostics.
impl From<ValidationError> for crate::check::errors::CheckError {
    fn from(error: ValidationError) -> Self {
        use crate::check::errors::CheckError;
        match error {
            ValidationError::Located { origin, error } => CheckError::Located {
                origin,
                error: Box::new((*error).into()),
            },
            ValidationError::UnknownRelation { name, span } => {
                CheckError::UnknownRelation { name, span }
            }
            ValidationError::UnknownParameterType { span, .. }
            | ValidationError::JoinNeedsColumns { span }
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
}

/// Validate references and outputs with the relation and operator catalogs selected at the edge.
#[derive(Debug)]
pub struct ValidationService<C, O, I> {
    /// Relations available to query sources.
    catalog: C,
    /// Operations and their argument signatures.
    operators: O,
    /// Instruments supplied by the checker.
    instruments: I,
}
impl<C: Catalog, O: OperatorCatalog, I: Instruments> ValidationService<C, O, I> {
    /// Bind both catalogs and the recorder before admitting queries.
    #[must_use = "use the validator to check linked programs"]
    pub const fn new(catalog: C, operators: O, instruments: I) -> Self {
        Self {
            catalog,
            operators,
            instruments,
        }
    }
    /// Validate that every relation, step, operator, and parameter in `program` exists.
    fn validate_with_observations(
        &self,
        program: &WrittenProgram,
        hosted: &[HostedRelation],
        named: &[crate::check::types::NamedRelationSchema],
        root_span: QuerySpan,
        observations: &[BoundObservationInput],
    ) -> Result<(), ValidationError> {
        crate::checking::service::validate_identities(program)?;
        let mut known = Known {
            linking: program.linked,
            steps: Vec::new(),
            hosted,
            named,
            span: root_span,
            observations,
        };
        for step in &program.steps {
            if program.linked == Linking::Unlinked
                && known.steps.iter().any(|existing| existing.0 == step.name.0)
            {
                return Err(ValidationError::DuplicateStep {
                    name: step.name.0.clone(),
                    span: step.span,
                });
            }
            let checked = match &step.expression {
                Expression::Select(select) => {
                    self.check_select(select, &known, &program.parameters)
                }
                Expression::Call(call) => self.check_call(call, &known, &program.parameters),
            };
            checked.map_err(|error| {
                if matches!(error, ValidationError::IncompatibleNamed { .. }) {
                    return error;
                }
                attributed(
                    error,
                    Option::<StepIdentity>::from(step.name.1)
                        .and_then(|identity| program.step_origins.get(&identity)),
                )
            })?;
            known.steps.push(&step.name);
        }
        self.check_program_outputs(program, &known)
    }

    /// Validate a `select` step's sources, join columns, and filter parameters.
    fn check_select(
        &self,
        select: &Select,
        known: &Known<'_>,
        parameters: &[ParameterDeclaration],
    ) -> Result<(), ValidationError> {
        self.check_source(&select.from, known)?;
        if let Joining::Joined(join) = &select.join {
            self.check_source(&join.source, known)?;
            if select.columns == Columns::Every {
                return Err(ValidationError::JoinNeedsColumns {
                    span: select.from.span,
                });
            }
        }
        check_conditions(&select.filters, parameters)
    }

    /// Validate that a `select` source names a known relation or earlier step.
    fn check_source(&self, source: &QuerySource, known: &Known<'_>) -> Result<(), ValidationError> {
        match &source.reference {
            SourceReference::Relation(text) => {
                self.check_relation(QueryView::from(spelling(text)), source.span, known)
            }
            SourceReference::Step(text) => check_step_reference(text, source.span, known),
        }
    }

    /// Validate that `text` names a declared relation or a catalog relation.
    fn check_relation(
        &self,
        text: QueryView<'_>,
        span: QuerySpan,
        known: &Known<'_>,
    ) -> Result<(), ValidationError> {
        if check_declared_relation(text, known)? == DeclaredRelationStatus::Declared {
            return Ok(());
        }
        match self.catalog.relation_named(<&str>::from(text).into()) {
            RelationLookup::Found(_) => Ok(()),
            RelationLookup::NotARelation => Err(ValidationError::UnknownRelation {
                name: <&str>::from(text).to_owned().into(),
                span,
            }),
        }
    }

    /// Validate an operator call's name, required arguments, parameter references, and relation inputs.
    fn check_call(
        &self,
        call: &Call,
        known: &Known<'_>,
        parameters: &[ParameterDeclaration],
    ) -> Result<(), ValidationError> {
        let shape = match self.operators.find(spelling(&call.name).into()) {
            OperatorLookup::Named(operator) => shape_for(operator),
            OperatorLookup::Unknown => None,
        };
        let Some(shape) = shape else {
            return Err(ValidationError::UnknownOperation {
                name: call.name.clone(),
                span: call.span,
            });
        };
        check_required_arguments(call, shape)?;
        for argument in &call.arguments {
            check_value(&argument.value, parameters, call)?;
            if is_input(shape.inputs, &argument.name) == ArgumentRole::Input {
                if let ArgumentValue::Text(text) = &argument.value {
                    self.check_relation(QueryView::from(spelling(text)), call.span, known)?;
                } else {
                    check_call_step_argument(&argument.value, call.span, known)?;
                }
            }
        }
        Ok(())
    }

    /// Validate observations and the emitted step after resolving the input steps.
    fn check_program_outputs(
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

impl<C: Catalog + Send + Sync, O: OperatorCatalog + Send + Sync, I: Instruments> Validation
    for ValidationService<C, O, I>
{
    fn validate(
        &self,
        program: &WrittenProgram,
        request: &QueryRequest,
    ) -> Result<Vec<PlanParameter>, ValidationError> {
        self.instruments
            .measure(RyoqlPoint::CheckValidate.into(), || {
                self.validate_with_observations(
                    program,
                    &request.hosted,
                    &request.named,
                    QuerySpan {
                        start: 0.into(),
                        end: <&str>::from(crate::ryo_ql_syntax::service::root(&request.text))
                            .len()
                            .into(),
                    },
                    &request.observations,
                )?;
                resolve_parameters(&program.parameters)
            })
    }
}

/// Resolve every parameter declaration to its typed plan input.
fn resolve_parameters(
    parameters: &[ParameterDeclaration],
) -> Result<Vec<PlanParameter>, ValidationError> {
    parameters
        .iter()
        .map(|decl| {
            crate::operation_shapes::constants::parameter_kind_named(spelling(&decl.kind))
                .map(|kind| PlanParameter {
                    name: spelling(&decl.parameter).to_owned().into(),
                    kind,
                })
                .ok_or_else(|| ValidationError::UnknownParameterType {
                    span: decl.span,
                    kind: decl.kind.clone(),
                })
        })
        .collect()
}

/// Resolve a reference to a preceding step or an observation input.
fn check_step_reference(
    text: &StepName,
    span: QuerySpan,
    known: &Known<'_>,
) -> Result<(), ValidationError> {
    let exists = match Option::<StepIdentity>::from(text.1) {
        Some(identity) => known
            .steps
            .iter()
            .any(|step| Option::<StepIdentity>::from(step.1) == Some(identity)),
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

/// Check all matching declarations before falling back to the built-in catalog.
fn check_declared_relation(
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

/// Validate an operator input that names a step or an observation.
fn check_call_step_argument(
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
            let visible = match Option::<StepIdentity>::from(step.1) {
                Some(identity) => known
                    .steps
                    .iter()
                    .any(|existing| Option::<StepIdentity>::from(existing.1) == Some(identity)),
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

/// Reject the first missing input or required argument.
fn check_required_arguments(call: &Call, shape: &OperationShape) -> Result<(), ValidationError> {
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

/// Check parameter declarations throughout a filter expression.
fn check_conditions(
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

/// Check parameter references in a scalar, list or map argument.
fn check_value(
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

/// That the step `text` reads is one the program has declared before it.
fn check_step(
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
