//! Resolution of steps, catalog/named/hosted/observation relations, and relation-valued call inputs.

use crate::lower::types::WrittenText;
use crate::typing::concepts::checks::service::{bad_arg, find_arg};
use crate::typing::errors::TypingError;
use crate::typing::interface::TypingContext;
use crate::typing::types::ArgumentFault;
use crate::typing::types::{
    NativeEdges, RelationLookupKey, SlotName, TypedColumn, TypedStep, TypedStepCount, TypingState,
};
use ryo_operators::StepScope;
use ryo_relations::{NameRef, Vocabulary};
use ryo_ryoql::check::service::observation_binding_name_text;
use ryo_ryoql::syntax::service::{
    step_spelling_text, word_text_text, written_literal_text, written_relation_text,
};
use ryo_ryoql::{
    ArgumentValue, Call, CheckedQuery, QuerySource, QuerySpan, SourceReference, StepIdentified,
    StepIdentity, StepName,
};
use ryo_table::ColumnName;

/// Look up a previously defined step by [`StepName`].
pub(crate) fn find_step<'s, E>(
    state: &'s TypingState<'_, E>,
    name: &StepName,
) -> Result<&'s TypedStep, TypingError> {
    if let Some(id) = step_identity(name)
        && let Some(step) = state
            .steps
            .iter()
            .rev()
            .find(|step| step.name.as_ref().and_then(step_identity) == Some(id))
    {
        return Ok(step);
    }
    let spelling: &str = step_spelling_text(&name.0).into();
    state
        .steps
        .iter()
        .rev()
        .find(|step| {
            step.name.as_ref().is_some_and(|step_name| {
                let candidate: &str = step_spelling_text(&step_name.0).into();
                candidate == spelling
            })
        })
        .ok_or_else(|| TypingError::UnknownStep {
            name: WrittenText::from(spelling.to_owned()),
            span: state.span,
        })
}

/// Resolve a relation name against catalog, named declarations, hosted tables, or observations.
pub(crate) fn resolve_relation_step<E>(
    state: &TypingState<'_, E>,
    name: RelationLookupKey<'_>,
    span: QuerySpan,
) -> Result<TypedStep, TypingError>
where
    E: TypingContext,
{
    if let Some(step) = state.context.catalog_step(NameRef::from(name.0)) {
        return Ok(step);
    }
    if let Some(named) = state
        .query
        .named
        .iter()
        .find(|item| item.name.as_ref() == name.0)
    {
        let fields = named
            .columns
            .iter()
            .map(|col| TypedColumn {
                name: col.name.clone(),
                kind: col.kind,
                words: Vocabulary::Open,
            })
            .collect();
        return Ok(TypedStep {
            name: None,
            fields,
            scope: StepScope::PerFile,
            native_edges: NativeEdges::Other,
        });
    }
    if let Some(host) = state
        .query
        .hosted
        .iter()
        .find(|item| item.name.as_ref() == name.0)
    {
        let fields = host
            .columns
            .iter()
            .map(|col| TypedColumn {
                name: ColumnName::from(col.name.as_ref().to_owned()),
                kind: state.context.host_cell_kind(col.kind),
                words: Vocabulary::Open,
            })
            .collect();
        return Ok(TypedStep {
            name: None,
            fields,
            scope: StepScope::CrossFile,
            native_edges: NativeEdges::Other,
        });
    }
    if let Some(obs) = state.query.observations.iter().find(|item| {
        let obs_name: &str = observation_binding_name_text(&item.name).into();
        obs_name == name.0
    }) {
        let fields = obs
            .columns
            .iter()
            .map(|col| TypedColumn {
                name: col.name.clone(),
                kind: col.kind,
                words: Vocabulary::Open,
            })
            .collect();
        return Ok(TypedStep {
            name: None,
            fields,
            scope: obs.scope,
            native_edges: NativeEdges::Other,
        });
    }
    Err(TypingError::UnknownRelation {
        name: WrittenText::from(name.0.to_owned()),
        span,
    })
}

/// Resolve a [`QuerySource`] into a [`TypedStep`].
pub(crate) fn resolve_source<E>(
    state: &TypingState<'_, E>,
    source: &QuerySource,
) -> Result<TypedStep, TypingError>
where
    E: TypingContext,
{
    match &source.reference {
        SourceReference::Relation(rel) => {
            let rel_name: &str = written_relation_text(rel).into();
            resolve_relation_step(state, RelationLookupKey(rel_name), source.span)
        }
        SourceReference::Step(name) => {
            if let Ok(step) = find_step(state, name) {
                return Ok(step.clone());
            }
            let spelling: &str = step_spelling_text(&name.0).into();
            if state.query.observations.iter().any(|obs| {
                let obs_name: &str = observation_binding_name_text(&obs.name).into();
                obs_name == spelling
            }) {
                return resolve_relation_step(state, RelationLookupKey(spelling), source.span);
            }
            Err(TypingError::UnknownStep {
                name: WrittenText::from(spelling.to_owned()),
                span: state.span,
            })
        }
    }
}

/// Resolve a relation-valued call argument into its [`TypedStep`].
pub(crate) fn call_input<E>(
    state: &TypingState<'_, E>,
    call: &Call,
    slot: SlotName,
) -> Result<TypedStep, TypingError>
where
    E: TypingContext,
{
    let arg = find_arg(call, slot)?;
    match &arg.value {
        ArgumentValue::Text(rel) => {
            let rel_name: &str = written_literal_text(rel).into();
            resolve_relation_step(state, RelationLookupKey(rel_name), call.span)
        }
        ArgumentValue::Step(step) => {
            if let Ok(found) = find_step(state, step) {
                return Ok(found.clone());
            }
            let spelling: &str = step_spelling_text(&step.0).into();
            if state.query.observations.iter().any(|obs| {
                let obs_name: &str = observation_binding_name_text(&obs.name).into();
                obs_name == spelling
            }) {
                return resolve_relation_step(state, RelationLookupKey(spelling), call.span);
            }
            Err(TypingError::UnknownStep {
                name: WrittenText::from(spelling.to_owned()),
                span: state.span,
            })
        }
        ArgumentValue::Word(word) => {
            let spelling: &str = word_text_text(word).into();
            if let Some(found) = state.steps.iter().rev().find(|step| {
                step.name.as_ref().is_some_and(|step_name| {
                    let candidate: &str = step_spelling_text(&step_name.0).into();
                    candidate == spelling
                })
            }) {
                return Ok(found.clone());
            }
            if state.query.observations.iter().any(|obs| {
                let obs_name: &str = observation_binding_name_text(&obs.name).into();
                obs_name == spelling
            }) {
                return resolve_relation_step(state, RelationLookupKey(spelling), call.span);
            }
            Err(TypingError::UnknownStep {
                name: WrittenText::from(spelling.to_owned()),
                span: state.span,
            })
        }
        ArgumentValue::Number(_)
        | ArgumentValue::Parameter(_)
        | ArgumentValue::List(_)
        | ArgumentValue::Map(_) => Err(bad_arg(call, slot, ArgumentFault::ExpectedInput)),
    }
}

/// Construct a fresh typing state seeded with hosted declarations.
pub(crate) fn new_typing_state<'a, E>(query: &'a CheckedQuery, context: &'a E) -> TypingState<'a, E>
where
    E: TypingContext,
{
    let mut steps = Vec::with_capacity(query.hosted.len() + query.linked.steps.len());
    for host in &query.hosted {
        let fields = host
            .columns
            .iter()
            .map(|col| TypedColumn {
                name: ColumnName::from(col.name.as_ref().to_owned()),
                kind: context.host_cell_kind(col.kind),
                words: Vocabulary::Open,
            })
            .collect();
        steps.push(TypedStep {
            name: None,
            fields,
            scope: StepScope::CrossFile,
            native_edges: NativeEdges::Other,
        });
    }
    let step_count = TypedStepCount(steps.len());
    TypingState {
        query,
        context,
        steps,
        step_count,
        span: query.linked.emit.span,
    }
}

/// Extract a step's assigned [`StepIdentity`], if any.
pub(crate) const fn step_identity(name: &StepName) -> Option<StepIdentity> {
    match name.1 {
        StepIdentified::Assigned(id) => Some(id),
        StepIdentified::Unassigned => None,
    }
}
