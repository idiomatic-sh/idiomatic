//! Resolution of steps, catalog/named/hosted/observation relations, and relation-valued call inputs.
use super::interface::UnresolvedResolve;
use crate::typing::concepts::checks::interface::ChecksServicePort;

use super::interface::ResolveServicePort;
use crate::lower::errors::WrittenText;

use crate::typing::errors::TypingError;
use crate::typing::types::{
    ArgumentFault, NativeEdges, RelationLookupKey, SlotName, TypedStep, TypingState,
};
use instrumentation::Instruments;
use ryo_operators::prepare::types::StepScope;
use ryo_relations::description::types::ColumnDescription;
use ryo_relations::description::types::RelationName;
use ryo_relations::terms::types::Vocabulary;
use ryo_ryoql::query_syntax::types::ArgumentValue;
use ryo_ryoql::query_syntax::types::Call;
use ryo_ryoql::query_syntax::types::QuerySource;
use ryo_ryoql::query_syntax::types::SourceReference;
use ryo_ryoql::query_tokens::types::QuerySpan;
use ryo_ryoql::query_tokens::types::StepIdentified;
use ryo_ryoql::query_tokens::types::StepIdentity;
use ryo_ryoql::query_tokens::types::StepName;

/// Resolve a select source to its typed schema.
#[derive(Debug)]
pub(super) struct ResolveService<I, ChecksOps> {
    /// Selected checks operations.
    checks: ChecksOps,

    /// Shared with the typing service.
    instruments: I,
}

impl<ChecksOps: ChecksServicePort, I: Instruments> ResolveService<I, ChecksOps> {
    /// Bind the query's recorder and direct dependencies.
    pub(super) const fn new(checks: ChecksOps, instruments: I) -> Self {
        Self {
            checks,
            instruments,
        }
    }
}

impl<ChecksOps: ChecksServicePort, I: Instruments> ResolveServicePort
    for ResolveService<I, ChecksOps>
{
    fn find_step<'s>(
        &self,
        state: &'s TypingState<'_>,
        name: &StepName,
    ) -> Result<&'s TypedStep, TypingError> {
        find_step(state, name)
    }
    fn resolve_relation_step(
        &self,
        state: &TypingState<'_>,
        name: RelationLookupKey<'_>,
        span: QuerySpan,
    ) -> Result<TypedStep, TypingError> {
        resolve_relation_step(state, name, span)
    }
    fn call_input(
        &self,
        state: &TypingState<'_>,
        call: &Call,
        slot: SlotName,
    ) -> Result<TypedStep, TypingError> {
        self.call_input(state, call, slot)
    }
    fn step_identity(&self, name: &StepName) -> Result<StepIdentity, UnresolvedResolve> {
        step_identity(name).ok_or(UnresolvedResolve)
    }

    /// Resolve a [`QuerySource`] into a [`TypedStep`].
    fn resolve_source(
        &self,
        state: &TypingState<'_>,
        source: &QuerySource,
    ) -> Result<TypedStep, TypingError> {
        let point = concat!(module_path!(), stringify!(::resolve_source)).into();
        self.instruments.measure(point, || match &source.reference {
            SourceReference::Relation(rel) => {
                let rel_name: &str = rel.as_ref();
                resolve_relation_step(state, RelationLookupKey(rel_name), source.span)
            }
            SourceReference::Step(name) => {
                if let Ok(step) = find_step(state, name) {
                    return Ok(step.clone());
                }
                let spelling: &str = name.0.as_ref();
                if state.query.observations.iter().any(|obs| {
                    let obs_name: &str = obs.name.as_ref();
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

/// Look up a previously defined step by [`StepName`].
fn find_step<'s>(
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
    let spelling: &str = name.0.as_ref();
    state
        .steps
        .iter()
        .rev()
        .find(|step| {
            step.name.as_ref().is_some_and(|step_name| {
                let candidate: &str = step_name.0.as_ref();
                candidate == spelling
            })
        })
        .ok_or_else(|| TypingError::UnknownStep {
            name: WrittenText::from(spelling.to_owned()),
            span: state.span,
        })
}

/// Resolve a relation name against catalog, named declarations, hosted tables, or observations.
fn resolve_relation_step(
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
        let obs_name: &str = item.name.as_ref();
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

/// Extract a step's assigned [`StepIdentity`], if any.
const fn step_identity(name: &StepName) -> Option<StepIdentity> {
    match name.1 {
        StepIdentified::Assigned(id) => Some(id),
        StepIdentified::Unassigned => None,
    }
}

impl<ChecksOps: ChecksServicePort, I: Instruments> ResolveService<I, ChecksOps> {
    /// Resolve a relation-valued call argument into its [`TypedStep`].
    fn call_input(
        &self,
        state: &TypingState<'_>,
        call: &Call,
        slot: SlotName,
    ) -> Result<TypedStep, TypingError> {
        let arg = self.checks.find_arg(call, slot)?;
        match &arg.value {
            ArgumentValue::Text(rel) => {
                let rel_name: &str = rel.as_ref();
                resolve_relation_step(state, RelationLookupKey(rel_name), call.span)
            }
            ArgumentValue::Step(step) => {
                if let Ok(found) = find_step(state, step) {
                    return Ok(found.clone());
                }
                let spelling: &str = step.0.as_ref();
                if state.query.observations.iter().any(|obs| {
                    let obs_name: &str = obs.name.as_ref();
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
                let spelling: &str = word.as_ref();
                if let Some(found) = state.steps.iter().rev().find(|step| {
                    step.name.as_ref().is_some_and(|step_name| {
                        let candidate: &str = step_name.0.as_ref();
                        candidate == spelling
                    })
                }) {
                    return Ok(found.clone());
                }
                if state.query.observations.iter().any(|obs| {
                    let obs_name: &str = obs.name.as_ref();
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
            | ArgumentValue::Map(_) => {
                Err(self
                    .checks
                    .bad_arg(call, slot, ArgumentFault::ExpectedInput))
            }
        }
    }
}
