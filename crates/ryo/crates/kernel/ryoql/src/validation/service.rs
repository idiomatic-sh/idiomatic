//! The `validation` service: free functions that check a program against ryo's own relations, with no IO and no
//! ports: every name a query writes names something. The types are checked where the names are resolved, in `lowering`.

use crate::program::service::identity_of;
use crate::program::service::spelling;

use ryo_operators::{OperatorLookup, OperatorWord};
use ryo_relations::{HostedRelation, RelationLookup};

use super::errors::{ValidationError, attributed};
use super::types::Known;
use crate::operation_shapes::constants::slot_name;
use crate::operation_shapes::service::{is_input, shape_named};
use crate::operation_shapes::types::ArgumentRole;
use crate::program::types::{ParameterDeclaration, WrittenProgram};
use crate::query_syntax::types::{
    ArgumentValue, Call, Columns, Condition, Expression, Filter, Joining, QuerySource, Select,
    SourceReference, WrittenOperand,
};
use crate::query_tokens::types::{Attribution, Linking};
use crate::query_tokens::types::{QuerySpan, QueryView};
use std::collections::BTreeSet;

/// Checks that every name a program writes exists and every call has its required arguments; the first fault is answered.
pub(crate) fn validate_with_observations(
    program: &WrittenProgram,
    lookup_relation: &impl Fn(QueryView<'_>) -> RelationLookup,
    hosted: &[HostedRelation],
    named: &[crate::check::types::NamedRelationSchema],
    root_span: QuerySpan,
    find_operator: &impl Fn(OperatorWord<'_>) -> OperatorLookup,
    observations: &[crate::check::types::BoundObservationInput],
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
            && known.steps.iter().any(|known| known.0 == step.name.0)
        {
            return Err(ValidationError::DuplicateStep {
                name: step.name.0.clone(),
                span: step.span,
            });
        }
        let checked = match &step.expression {
            Expression::Select(select) => {
                check_select(select, &known, lookup_relation, &program.parameters)
            }
            Expression::Call(call) => check_call(
                find_operator,
                call,
                &known,
                lookup_relation,
                &program.parameters,
            ),
        };
        checked.map_err(|error| {
            if matches!(error, ValidationError::IncompatibleNamed { .. }) {
                return error;
            }
            attributed(
                error,
                identity_of(step.name.1).and_then(|identity| program.step_origins.get(&identity)),
            )
        })?;
        known.steps.push(&step.name);
    }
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
}

/// That a `select` reads known sources, names columns when it joins, and filters only on declared parameters.
fn check_select(
    select: &Select,
    known: &Known<'_>,
    lookup_relation: &impl Fn(QueryView<'_>) -> RelationLookup,
    parameters: &[ParameterDeclaration],
) -> Result<(), ValidationError> {
    check_source(&select.from, known, lookup_relation)?;
    if let Joining::Joined(join) = &select.join {
        check_source(&join.source, known, lookup_relation)?;
        if select.columns == Columns::Every {
            return Err(ValidationError::JoinNeedsColumns {
                span: select.from.span,
            });
        }
    }
    check_conditions(&select.filters, parameters)
}

/// That the source a statement reads, a relation or an earlier step, is one the program can read.
fn check_source(
    source: &QuerySource,
    known: &Known<'_>,
    lookup_relation: &impl Fn(QueryView<'_>) -> RelationLookup,
) -> Result<(), ValidationError> {
    match &source.reference {
        SourceReference::Relation(text) => check_relation(
            QueryView::from(spelling(text)),
            source.span,
            lookup_relation,
            known,
        ),
        SourceReference::Step(text) => {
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
                    span: source.span,
                })
            }
        }
    }
}

/// That the relation `text` names is one the host offers or one of the catalog's.
fn check_relation(
    text: QueryView<'_>,
    span: QuerySpan,
    lookup_relation: &impl Fn(QueryView<'_>) -> RelationLookup,
    known: &Known<'_>,
) -> Result<(), ValidationError> {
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
        return Ok(());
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
        return Ok(());
    }
    match lookup_relation(text) {
        RelationLookup::Found(_) => Ok(()),
        RelationLookup::NotARelation => Err(ValidationError::UnknownRelation {
            name: <&str>::from(text).to_owned().into(),
            span,
        }),
    }
}

/// That `call` names an operation the language has and gives it the arguments its shape asks for, each of the right kind.
fn check_call(
    find_operator: &impl Fn(OperatorWord<'_>) -> OperatorLookup,
    call: &Call,
    known: &Known<'_>,
    lookup_relation: &impl Fn(QueryView<'_>) -> RelationLookup,
    parameters: &[ParameterDeclaration],
) -> Result<(), ValidationError> {
    let Some(shape) = shape_named(find_operator, &call.name) else {
        return Err(ValidationError::UnknownOperation {
            name: call.name.clone(),
            span: call.span,
        });
    };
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
    for argument in &call.arguments {
        check_value(&argument.value, parameters, call)?;
        if is_input(shape.inputs, &argument.name) == ArgumentRole::Input {
            match &argument.value {
                ArgumentValue::Text(text) => {
                    check_relation(
                        QueryView::from(spelling(text)),
                        call.span,
                        lookup_relation,
                        known,
                    )?;
                }
                ArgumentValue::Word(text)
                    if known
                        .observations
                        .iter()
                        .any(|bound| spelling(&bound.name) == spelling(text)) => {}
                ArgumentValue::Word(text) if known.linking == Linking::Unlinked => {
                    check_step(QueryView::from(spelling(text)), call.span, known)?;
                }
                ArgumentValue::Word(text) => {
                    return Err(ValidationError::UnknownStep {
                        name: spelling(text).to_owned().into(),
                        span: call.span,
                    });
                }
                ArgumentValue::Step(step) => {
                    let visible = match identity_of(step.1) {
                        Some(identity) => known
                            .steps
                            .iter()
                            .any(|known| identity_of(known.1) == Some(identity)),
                        None => known
                            .observations
                            .iter()
                            .any(|bound| spelling(&bound.name) == spelling(&step.0)),
                    };
                    if !visible {
                        return Err(ValidationError::UnknownStep {
                            name: step.0.clone(),
                            span: call.span,
                        });
                    }
                }
                ArgumentValue::Number(_)
                | ArgumentValue::Parameter(_)
                | ArgumentValue::List(_)
                | ArgumentValue::Map(_) => {}
            }
        }
    }
    Ok(())
}

/// That each parameter the tests of `conditions` read, however deep in an `or`, is declared.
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

/// Every parameter an argument reads, however deep in a list or a map, was declared.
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
