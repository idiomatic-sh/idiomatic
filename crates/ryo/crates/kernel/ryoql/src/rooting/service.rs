//! The `rooting` service: free functions named by verb over the identities and origins the root of a bundle is given.

use crate::checking::types::ImportIndex;
use crate::linking::errors::LinkingError;
use crate::linking::service::located;
use crate::linking::service::source_id;
use crate::operation_shapes::service::shape_named;
use crate::program::service::shared_trace;
use crate::program::types::FragmentProgram;
use crate::program::types::WrittenProgram;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::SourceReference;
use crate::query_tokens::types::QueryOrigin;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::StepIdentity;
use ryo_operators::{OperatorLookup, OperatorWord};
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Completes source-local identities for syntax ports that return named, unlinked programs.
pub(crate) fn assign_root_identities(program: &mut WrittenProgram) {
    let mut next = program
        .steps
        .iter()
        .filter_map(|step| crate::program::service::identity_of(step.name.1).map(u64::from))
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    for step in &mut program.steps {
        if crate::program::service::identity_of(step.name.1).is_none() {
            step.name.1 = crate::program::service::identified(Some(StepIdentity::from(next)));
            next = next.saturating_add(1);
        }
    }
    for place in 0..program.steps.len() {
        let (preceding, current) = program.steps.split_at_mut(place);
        if let Some(step) = current.first_mut()
            && let Expression::Select(select) = &mut step.expression
        {
            let sources = std::iter::once(&mut select.from).chain(match &mut select.join {
                crate::query_syntax::types::Joining::Alone => None,
                crate::query_syntax::types::Joining::Joined(join) => Some(&mut join.source),
            });
            for source in sources {
                if let SourceReference::Step(reference) = &mut source.reference
                    && crate::program::service::identity_of(reference.1).is_none()
                {
                    reference.1 = crate::program::service::identified(
                        preceding
                            .iter()
                            .rev()
                            .find(|candidate| candidate.name.0 == reference.0)
                            .and_then(|candidate| {
                                crate::program::service::identity_of(candidate.name.1)
                            }),
                    );
                }
            }
        }
    }
    for output in &mut program.observations {
        if crate::program::service::identity_of(output.step.1).is_none() {
            output.step.1 = crate::program::service::identified(
                program
                    .steps
                    .iter()
                    .rev()
                    .find(|step| step.name.0 == output.step.0)
                    .and_then(|step| crate::program::service::identity_of(step.name.1)),
            );
        }
    }
    if crate::program::service::identity_of(program.emit.step.1).is_none() {
        program.emit.step.1 = crate::program::service::identified(
            program
                .steps
                .iter()
                .rev()
                .find(|step| step.name.0 == program.emit.step.0)
                .and_then(|step| crate::program::service::identity_of(step.name.1)),
        );
    }
}

/// Assigns root source locations to parser nodes not already attributed to fragments.
pub(crate) fn attribute_root(program: &mut WrittenProgram, root: &QuerySourceId) {
    for import in &program.imports {
        program.origins.push(QueryOrigin {
            source_id: root.clone(),
            span: import.span,
            trace: shared_trace(Arc::default()),
        });
    }
    for step in &program.steps {
        if let Some(identity) = crate::program::service::identity_of(step.name.1) {
            let _root_step_origin =
                program
                    .step_origins
                    .entry(identity)
                    .or_insert_with(|| QueryOrigin {
                        source_id: root.clone(),
                        span: step.span,
                        trace: shared_trace(Arc::default()),
                    });
        }
        program.origins.push(QueryOrigin {
            source_id: root.clone(),
            span: step.span,
            trace: shared_trace(Arc::default()),
        });
        if let Expression::Call(call) = &step.expression {
            program.origins.push(QueryOrigin {
                source_id: root.clone(),
                span: call.span,
                trace: shared_trace(Arc::default()),
            });
        }
    }
    program.origins.push(QueryOrigin {
        source_id: root.clone(),
        span: program.emit.span,
        trace: shared_trace(Arc::default()),
    });
    for output in &mut program.observations {
        let origin = QueryOrigin {
            source_id: root.clone(),
            span: output.span,
            trace: shared_trace(Arc::default()),
        };
        output.origin = crate::query_tokens::types::Attribution::Located(origin.clone());
        program.origins.push(origin);
    }
    program.emit_origin = crate::query_tokens::types::Attribution::Located(QueryOrigin {
        source_id: root.clone(),
        span: program.emit.span,
        trace: shared_trace(Arc::default()),
    });
}

/// Root local definitions cannot shadow external inputs; hygienic private fragment definitions remain local.
pub(crate) fn bind_declared_sources(
    find_operator: &impl Fn(OperatorWord<'_>) -> OperatorLookup,
    root: &mut WrittenProgram,
    observations: &[crate::check::types::BoundObservationInput],
    imports: &ImportIndex,
    fragments: &BTreeMap<QuerySourceId, FragmentProgram>,
    source: &QuerySourceId,
) -> Result<(), LinkingError> {
    let names: BTreeSet<_> = observations
        .iter()
        .map(|input| crate::program::service::spelling(&input.name))
        .collect();
    if names.is_empty() {
        return Ok(());
    }
    for step in &root.steps {
        if names.contains(crate::program::service::spelling(&step.name.0)) {
            return Err(located(
                source,
                step.span,
                &[],
                format!(
                    "step `{}` conflicts with a declared observation input",
                    step.name.0
                ),
            ));
        }
    }
    for step in &mut root.steps {
        match &mut step.expression {
            Expression::Select(select) => {
                let joined = match &mut select.join {
                    crate::query_syntax::types::Joining::Alone => None,
                    crate::query_syntax::types::Joining::Joined(join) => Some(&mut join.source),
                };
                for input in std::iter::once(&mut select.from).chain(joined) {
                    if let SourceReference::Step(name) = &input.reference
                        && crate::program::service::identity_of(name.1).is_none()
                        && names.contains(crate::program::service::spelling(&name.0))
                    {
                        input.reference =
                            SourceReference::Relation(crate::program::service::owned::<
                                crate::syntax::types::WrittenRelation,
                            >(
                                crate::program::service::spelling(&name.0).into(),
                            ));
                    }
                }
            }
            Expression::Call(call) => {
                let shape = shape_named(find_operator, &call.name);
                let fragment = imports
                    .0
                    .get(crate::program::service::spelling(&call.name))
                    .map(|import| source_id(source, import))
                    .transpose()?
                    .and_then(|id| fragments.get(&id));
                for argument in &mut call.arguments {
                    let relation_input = shape.is_some_and(|shape| {
                        crate::operation_shapes::service::is_input(shape.inputs, &argument.name)
                            == crate::operation_shapes::types::ArgumentRole::Input
                    }) || fragment.is_some_and(|fragment| {
                        fragment.inputs.iter().any(|input| {
                            crate::program::service::spelling(&input.name)
                                == crate::program::service::spelling(&argument.name)
                        })
                    });
                    if !relation_input {
                        continue;
                    }
                    let external = match &argument.value {
                        ArgumentValue::Word(name)
                            if names.contains(crate::program::service::spelling(name)) =>
                        {
                            Some(crate::program::service::spelling(name).into())
                        }
                        ArgumentValue::Step(name)
                            if crate::program::service::identity_of(name.1).is_none()
                                && names.contains(crate::program::service::spelling(&name.0)) =>
                        {
                            Some(crate::program::service::spelling(&name.0).into())
                        }
                        ArgumentValue::Word(_)
                        | ArgumentValue::Step(_)
                        | ArgumentValue::Text(_)
                        | ArgumentValue::Number(_)
                        | ArgumentValue::Parameter(_)
                        | ArgumentValue::List(_)
                        | ArgumentValue::Map(_) => None,
                    };
                    if let Some(name) = external {
                        argument.value = ArgumentValue::Text(crate::program::service::owned::<
                            crate::syntax::types::WrittenLiteral,
                        >(name));
                    }
                }
            }
        }
    }
    Ok(())
}
