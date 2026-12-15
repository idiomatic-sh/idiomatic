//! Resolution of steps, catalog/named/hosted/observation relations, and relation-valued call inputs.
use super::interface::ResolveServicePort;
use crate::lower::types::WrittenText;
use crate::typing::concepts::checks::service as checks;
use crate::typing::errors::TypingError;
use crate::typing::types::{
    ArgumentFault, NativeEdges, RelationLookupKey, SlotName, TypedStep, TypingState,
};
use instrumentation::Instruments;
use ryo_operators::StepScope;
use ryo_relations::description::types::{ColumnDescription, RelationName};
use ryo_relations::terms::types::Vocabulary;
use ryo_ryoql::check::service as check;
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{
    ArgumentValue, Call, QuerySource, QuerySpan, SourceReference, StepIdentified, StepIdentity,
    StepName,
};

/// Look up a previously defined step by [`StepName`].
pub(crate) fn find_step<'s>(
    state: &'s TypingState<'_>,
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
    let spelling: &str = ryo_ql_syntax::step_spelling_text(&name.0).into();
    state
        .steps
        .iter()
        .rev()
        .find(|step| {
            step.name.as_ref().is_some_and(|step_name| {
                let candidate: &str = ryo_ql_syntax::step_spelling_text(&step_name.0).into();
                candidate == spelling
            })
        })
        .ok_or_else(|| TypingError::UnknownStep {
            name: WrittenText::from(spelling.to_owned()),
            span: state.span,
        })
}

/// Resolve a relation name against catalog, named declarations, hosted tables, or observations.
pub(crate) fn resolve_relation_step(
    state: &TypingState<'_>,
    name: RelationLookupKey<'_>,
    span: QuerySpan,
) -> Result<TypedStep, TypingError> {
    let lookup_key = RelationName::from(name.0.to_owned());
    if let Some(step) = state.catalog_steps.get(&lookup_key) {
        return Ok(step.clone());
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
            .map(|col| ColumnDescription {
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
    if let Some(idx) = state
        .query
        .hosted
        .iter()
        .position(|item| item.name.as_ref() == name.0)
        && let Some(hosted_step) = state.steps.get(idx)
    {
        return Ok(hosted_step.clone());
    }
    if let Some(obs) = state.query.observations.iter().find(|item| {
        let obs_name: &str = check::observation_binding_name_text(&item.name).into();
        obs_name == name.0
    }) {
        let fields = obs
            .columns
            .iter()
            .map(|col| ColumnDescription {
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

/// Resolve a select source to its typed schema.
#[derive(Debug)]
pub(super) struct ResolveService<'i, I> {
    /// Shared with the typing service.
    instruments: &'i I,
}

impl<'i, I: Instruments> ResolveService<'i, I> {
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ResolveServicePort for ResolveService<'_, I> {
    /// Resolve a [`QuerySource`] into a [`TypedStep`].
    fn resolve_source(
        &self,
        state: &TypingState<'_>,
        source: &QuerySource,
    ) -> Result<TypedStep, TypingError> {
        let point = concat!(module_path!(), stringify!(::resolve_source)).into();
        self.instruments.measure(point, || match &source.reference {
            SourceReference::Relation(rel) => {
                let rel_name: &str = ryo_ql_syntax::written_relation_text(rel).into();
                resolve_relation_step(state, RelationLookupKey(rel_name), source.span)
            }
            SourceReference::Step(name) => {
                if let Ok(step) = find_step(state, name) {
                    return Ok(step.clone());
                }
                let spelling: &str = ryo_ql_syntax::step_spelling_text(&name.0).into();
                if state.query.observations.iter().any(|obs| {
                    let obs_name: &str = check::observation_binding_name_text(&obs.name).into();
                    obs_name == spelling
                }) {
                    return resolve_relation_step(state, RelationLookupKey(spelling), source.span);
                }
                Err(TypingError::UnknownStep {
                    name: WrittenText::from(spelling.to_owned()),
                    span: state.span,
                })
            }
        })
    }
}

/// Resolve a relation-valued call argument into its [`TypedStep`].
pub(crate) fn call_input(
    state: &TypingState<'_>,
    call: &Call,
    slot: SlotName,
) -> Result<TypedStep, TypingError> {
    let arg = checks::find_arg(call, slot)?;
    match &arg.value {
        ArgumentValue::Text(rel) => {
            let rel_name: &str = ryo_ql_syntax::written_literal_text(rel).into();
            resolve_relation_step(state, RelationLookupKey(rel_name), call.span)
        }
        ArgumentValue::Step(step) => {
            if let Ok(found) = find_step(state, step) {
                return Ok(found.clone());
            }
            let spelling: &str = ryo_ql_syntax::step_spelling_text(&step.0).into();
            if state.query.observations.iter().any(|obs| {
                let obs_name: &str = check::observation_binding_name_text(&obs.name).into();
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
            let spelling: &str = ryo_ql_syntax::word_text_text(word).into();
            if let Some(found) = state.steps.iter().rev().find(|step| {
                step.name.as_ref().is_some_and(|step_name| {
                    let candidate: &str = ryo_ql_syntax::step_spelling_text(&step_name.0).into();
                    candidate == spelling
                })
            }) {
                return Ok(found.clone());
            }
            if state.query.observations.iter().any(|obs| {
                let obs_name: &str = check::observation_binding_name_text(&obs.name).into();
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
        | ArgumentValue::Map(_) => Err(checks::bad_arg(call, slot, ArgumentFault::ExpectedInput)),
    }
}

/// Extract a step's assigned [`StepIdentity`], if any.
pub(crate) const fn step_identity(name: &StepName) -> Option<StepIdentity> {
    match name.1 {
        StepIdentified::Assigned(id) => Some(id),
        StepIdentified::Unassigned => None,
    }
}
