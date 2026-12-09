//! Two-pass pack expansion (producers first, then deferred observers) and rollback.

use crate::expansion::concepts::state::service::{
    col_num, collect_imports, lookup_step, parameter_name, step_binding,
};
use crate::expansion::concepts::state::types::{
    ObservationVisibility, ObservedOutputKey, PackExpander, ProgramScope, RelationLen,
    RollbackMark, ShapeSlot, StepLen,
};
use crate::expansion::concepts::statements::service::lower_lets;
use crate::expansion::interface::ExpandRequest;
use crate::expansion::types::{
    ExpandedFailure, ExpandedPack, ExpandedRule, ExpandedUnplanned, Steps, StepsInner,
};
use crate::lower::types::{
    EmitSubject, PackRule, PlanEmit, PlanLoweringError, RuleEmit, RuleRole, WrittenText,
};
use ryo_operators::OperatorCatalog;
use ryo_relations::Catalog;
use ryo_ryoql::check::service::observation_name_text;
use ryo_ryoql::parse::service::{
    fragments as parsed_fragments, program as shared_program, text as unread_text,
};
use ryo_ryoql::syntax::service::{step_spelling_text, written_parameter_text};
use ryo_ryoql::{RuleProgram, WrittenProgram};
use ryo_table::Shape;
use ryo_tree::Presence;

/// Run the full two-pass expansion (producers first, then deferred observers) for one pack.
pub(crate) fn expand_pack_inner<C, O>(request: &ExpandRequest<'_, C, O>) -> ExpandedPack
where
    C: Catalog,
    O: OperatorCatalog,
{
    let mut expander = PackExpander {
        steps: Steps::from(StepsInner {
            calls: Vec::new(),
            readers: Vec::new(),
            inputs: Vec::new(),
            shapes: Vec::new(),
            emitted: Vec::new(),
            emits: std::collections::HashMap::new(),
            bases: Vec::new(),
            unwritten: RuleEmit::Unwritten,
            empty_shape: Shape::from(Vec::new()),
            file_inventory: if let ryo_relations::RelationLookup::Found(rel) =
                request.catalog.relation_named(ryo_relations::NameRef::from(
                    crate::partition::constants::FILE_INVENTORY_NAME,
                )) {
                Some(rel)
            } else {
                None
            },
        }),
        numbers: hashbrown::HashTable::new(),
        hasher: hashbrown::DefaultHashBuilder::default(),
        relations: Vec::new(),
        relation_index: hashbrown::HashMap::new(),
        fragments: parsed_fragments(&request.pack.fragments),
        instances: hashbrown::HashMap::new(),
        observed: hashbrown::HashMap::new(),
        observations_open: ObservationVisibility::Closed,
        catalog: request.catalog,
        operators: request.operators,
        hosted: request.hosted,
        declared: request.declared,
        bound_observations: request.bound_observations,
    };
    let mut rules = Vec::new();
    let mut unplanned = Vec::new();
    let mut deferred: Vec<&PackRule> = Vec::new();

    for rule in &request.pack.rules {
        let mark = RollbackMark {
            step_count: StepLen(expander.steps.as_ref().calls.len()),
            relation_count: RelationLen(expander.relations.len()),
        };
        let lowered = lower_pack_rule(&mut expander, rule);
        if let Err(ExpandedFailure::Lowering(PlanLoweringError::UnknownStep(name))) = &lowered
            && rule.context.observations.iter().any(|obs| {
                let obs_name: &str = observation_name_text(&obs.name).into();
                obs_name == name.as_ref()
            })
        {
            rollback(&mut expander, &mark);
            deferred.push(rule);
            continue;
        }
        record_rule(&mut expander, &mut rules, &mut unplanned, rule, lowered);
    }

    expander.observations_open = ObservationVisibility::Open;
    for rule in deferred {
        let lowered = lower_pack_rule(&mut expander, rule);
        record_rule(&mut expander, &mut rules, &mut unplanned, rule, lowered);
    }

    ExpandedPack {
        steps: expander.steps,
        relations: expander.relations,
        rules,
        unplanned,
    }
}

/// Roll back all steps, relations, and memo entries created after `mark`.
fn rollback<C, O>(expander: &mut PackExpander<'_, C, O>, mark: &RollbackMark) {
    let step_limit = mark.step_count.0;
    let relation_limit = mark.relation_count.0;
    let inner = expander.steps.as_mut();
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
        .retain(|_, step| usize::from(*step) < step_limit);
    expander
        .observed
        .retain(|_, step| usize::from(*step) < step_limit);
    expander.relations.truncate(relation_limit);
    expander
        .relation_index
        .retain(|_, rel| usize::try_from(u32::from(*rel)).unwrap_or(usize::MAX) < relation_limit);
}

/// Record a lowered rule outcome into `rules`, `unplanned`, and `Steps.emits`/`emitted`.
fn record_rule<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    rules: &mut Vec<ExpandedRule>,
    unplanned: &mut Vec<ExpandedUnplanned>,
    rule: &PackRule,
    lowered: Result<RuleEmit, ExpandedFailure>,
) {
    match lowered {
        Ok(emit) => {
            let inner = expander.steps.as_mut();
            if rule.role == RuleRole::Emits
                && let RuleEmit::Written(written) = &emit
                && let Some(slot) = inner.emitted.get_mut(usize::from(written.step))
            {
                *slot = Presence::Present;
            }
            drop(inner.emits.insert(rule.ordinal, emit.clone()));
            rules.push(ExpandedRule {
                ordinal: rule.ordinal,
                role: rule.role,
                emit,
            });
        }
        Err(failure) => {
            unplanned.push(ExpandedUnplanned {
                ordinal: rule.ordinal,
                role: rule.role,
                failure,
            });
        }
    }
}

/// Lower one [`PackRule`] into its [`RuleEmit`], recording any declared observations.
fn lower_pack_rule<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    rule: &PackRule,
) -> Result<RuleEmit, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    match &rule.program {
        RuleProgram::Parsed(shared) => {
            let program = shared_program(shared);
            lower_written_program(expander, rule, program)
        }
        RuleProgram::Unread(why) => {
            let reason: &str = unread_text(why).into();
            Err(ExpandedFailure::Lowering(PlanLoweringError::Unread(
                WrittenText::from(reason.to_owned()),
            )))
        }
    }
}

/// Lower a parsed [`WrittenProgram`] for `rule`.
fn lower_written_program<C, O>(
    expander: &mut PackExpander<'_, C, O>,
    rule: &PackRule,
    program: &WrittenProgram,
) -> Result<RuleEmit, ExpandedFailure>
where
    C: Catalog,
    O: OperatorCatalog,
{
    let mut scope = ProgramScope {
        imports: collect_imports(&program.imports),
        steps: hashbrown::HashMap::new(),
        parameters: hashbrown::HashMap::new(),
    };
    let given_params = rule.context.parameters.get(&rule.rule);
    for decl in &program.parameters {
        let param = parameter_name(written_parameter_text(&decl.parameter));
        let value = given_params
            .and_then(|map| map.get(&param))
            .ok_or_else(|| {
                ExpandedFailure::Lowering(PlanLoweringError::NotGiven(WrittenText::from(
                    param.as_ref().to_owned(),
                )))
            })?;
        drop(scope.parameters.insert(param, value.clone()));
    }
    lower_lets(
        expander,
        &mut scope,
        &rule.context,
        &program.steps,
        &program.emit_origin,
    )?;
    for obs in &program.observations {
        let step_name = step_binding(step_spelling_text(&obs.step.0));
        let step = lookup_step(&scope, step_name).map_err(ExpandedFailure::Lowering)?;
        let _prev = expander.observed.insert(
            ObservedOutputKey {
                rule: rule.ordinal,
                output: obs.name.clone(),
            },
            step,
        );
    }
    let emit_name = step_binding(step_spelling_text(&program.emit.step.0));
    let emit_step = lookup_step(&scope, emit_name).map_err(ExpandedFailure::Lowering)?;
    let inner = expander.steps.as_ref();
    let emit_shape = inner
        .shapes
        .get(usize::from(emit_step))
        .unwrap_or(&inner.empty_shape);
    let subject_str = program.emit.subject.as_ref();
    let subject_column = ryo_table::table::service::columns(emit_shape)
        .iter()
        .position(|col| col.name.as_ref() == subject_str)
        .map_or_else(
            || col_num(ShapeSlot(usize::default())),
            |index| col_num(ShapeSlot(index)),
        );
    Ok(RuleEmit::Written(PlanEmit {
        step: emit_step,
        subject: EmitSubject::from(subject_str.to_owned()),
        key: program.emit.key.clone(),
        subject_column,
    }))
}
