//! Pack expansion: initialization, rollback, rule recording, and emit building.
use super::interface::{ObserverAction, PackServicePort};
use crate::expansion::concepts::state::interface::StateServicePort;
use crate::expansion::concepts::state::types::{
    ObservationVisibility, ObservedOutputKey, PackExpander, ProgramScope, RollbackMark, StepBinding,
};
use crate::expansion::interface::ExpandRequest;
use crate::expansion::types::EmitSubject;
use crate::expansion::types::PlanEmit;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::RuleRole;
use crate::expansion::types::{
    ExpandedFailure, ExpandedRule, ExpandedUnplanned, Steps, StepsInner,
};
use crate::lower::errors::{PlanLoweringError, WrittenText};
use crate::lower::types::PackRule;
use crate::lower::types::RuleContext;
use hashbrown::{DefaultHashBuilder, HashMap as HashbrownHashMap, HashTable};
use instrumentation::Instruments;
use ryo_relations::catalog::types::RelationLookup;
use ryo_ryoql::program::types::WrittenProgram;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_tree::tree_read::types::Presence;
use std::collections::HashMap;

/// Roll back all steps, relations, and memo entries created after `mark`.
fn rollback(expander: &mut PackExpander<'_>, mark: &RollbackMark) {
    let step_limit = mark.step_count.0;
    let relation_limit = mark.relation_count.0;
    let inner = &mut expander.steps.0;
    inner.calls.truncate(step_limit);
    inner.shapes.truncate(step_limit);
    inner.emitted.truncate(step_limit);
    inner.bases.truncate(step_limit);
    inner.inputs.truncate(step_limit);
    inner.readers.truncate(step_limit);
    for reader_list in &mut inner.readers {
        reader_list.retain(|&reader| usize::from(reader) < step_limit);
    }
    expander
        .numbers
        .retain(|entry| usize::from(entry.step) < step_limit);
    expander
        .instances
        .retain(|_, outcome| usize::from(outcome.step) < step_limit);
    expander
        .observed
        .retain(|_, step| usize::from(*step) < step_limit);
    expander.relations.truncate(relation_limit);
    expander
        .relation_index
        .retain(|_, rel| usize::try_from(u32::from(*rel)).unwrap_or(usize::MAX) < relation_limit);
}

/// Resolve written observations and the rule's emit after expanding its statements.
#[derive(Debug)]
pub(super) struct PackService<I, S> {
    /// Shared with the expansion service.
    instruments: I,
    /// Resolves names in the same scope as rule statements.
    scopes: S,
}

impl<I: Instruments, S: StateServicePort> PackService<I, S> {
    /// Bind output resolution to the expansion service's instruments.
    pub(super) const fn new(instruments: I, scopes: S) -> Self {
        Self {
            instruments,
            scopes,
        }
    }
}

impl<I: Instruments, S: StateServicePort> PackServicePort for PackService<I, S> {
    /// Construct a fresh [`PackExpander`] for one expansion pass.
    fn begin_pack<'a>(
        &self,
        request: &ExpandRequest<'a>,
        file_inventory: RelationLookup,
    ) -> PackExpander<'a> {
        PackExpander {
            steps: Steps(StepsInner {
                calls: Vec::new(),
                readers: Vec::new(),
                inputs: Vec::new(),
                shapes: Vec::new(),
                emitted: Vec::new(),
                emits: HashMap::new(),
                bases: Vec::new(),
                unwritten: RuleEmit::Unwritten,
                empty_shape: Shape::from(Vec::new()),
                file_inventory,
            }),
            numbers: HashTable::new(),
            hasher: DefaultHashBuilder::default(),
            relations: Vec::new(),
            relation_index: HashbrownHashMap::new(),
            fragments: request.pack.fragments.as_ref(),
            instances: HashbrownHashMap::new(),
            observed: HashbrownHashMap::new(),
            observations_open: ObservationVisibility::Closed,
            hosted: request.hosted,
            declared: request.declared,
            bound_observations: request.bound_observations,
        }
    }
    /// Record emit use for planned rules and preserve refusal identity otherwise.
    fn record_rule(
        &self,
        expander: &mut PackExpander<'_>,
        rule: &PackRule,
        lowered: Result<RuleEmit, ExpandedFailure>,
    ) -> Result<ExpandedRule, ExpandedUnplanned> {
        match lowered {
            Ok(emit) => {
                let inner = &mut expander.steps.0;
                if rule.role == RuleRole::Emits
                    && let RuleEmit::Written(written) = &emit
                    && let Some(slot) = inner.emitted.get_mut(usize::from(written.step))
                {
                    *slot = Presence::Present;
                }
                drop(inner.emits.insert(rule.ordinal, emit.clone()));
                Ok(ExpandedRule {
                    ordinal: rule.ordinal,
                    role: rule.role,
                    emit,
                })
            }
            Err(failure) => Err(ExpandedUnplanned {
                ordinal: rule.ordinal,
                role: rule.role,
                failure,
            }),
        }
    }
    fn defer_observer(
        &self,
        expander: &mut PackExpander<'_>,
        mark: &RollbackMark,
        context: &RuleContext,
        missing: &WrittenText,
    ) -> ObserverAction {
        if expander.observations_open == ObservationVisibility::Closed
            && context.observations.iter().any(|obs| {
                let name: &str = obs.name.as_ref();
                name == missing.as_ref()
            })
        {
            rollback(expander, mark);
            ObserverAction::Retry
        } else {
            ObserverAction::Record
        }
    }
    fn finish_written_program(
        &self,
        expander: &mut PackExpander<'_>,
        scope: &ProgramScope<'_>,
        rule: &PackRule,
        program: &WrittenProgram,
    ) -> Result<RuleEmit, ExpandedFailure> {
        let point = concat!(module_path!(), stringify!(::finish_written_program)).into();
        let result = self.instruments.measure(point, || {
            for obs in &program.observations {
                let step_name = StepBinding(obs.step.0.as_ref());
                let step = self
                    .scopes
                    .lookup_step(scope, step_name)
                    .map_err(ExpandedFailure::Lowering)?;
                let _prev = expander.observed.insert(
                    ObservedOutputKey {
                        rule: rule.ordinal,
                        output: obs.name.clone(),
                    },
                    step,
                );
            }
            let emit_name = StepBinding(program.emit.step.0.as_ref());
            let emit_step = self
                .scopes
                .lookup_step(scope, emit_name)
                .map_err(ExpandedFailure::Lowering)?;
            let inner = &expander.steps.0;
            let emit_shape = inner
                .shapes
                .get(usize::from(emit_step))
                .unwrap_or(&inner.empty_shape);
            let subject_str = program.emit.subject.as_ref();
            let subject_column = emit_shape
                .as_ref()
                .iter()
                .position(|col| col.name.as_ref() == subject_str)
                .map(u32::try_from)
                .transpose()
                .map_err(|error| {
                    ExpandedFailure::Lowering(PlanLoweringError::Unread(WrittenText::from(
                        error.to_string(),
                    )))
                })?
                .map_or_else(|| ColumnNumber::from(0_u32), ColumnNumber::from);
            Ok(RuleEmit::Written(PlanEmit {
                step: emit_step,
                subject: EmitSubject::from(subject_str.to_owned()),
                key: program.emit.key.clone(),
                subject_column,
            }))
        });
        // A rejected producer must not publish a partial set of named outputs.
        // Step numbers can be shared across rules, so discard by producer identity.
        if result.is_err() && !program.observations.is_empty() {
            expander.observed.retain(|key, _| key.rule != rule.ordinal);
        }
        result
    }
}
