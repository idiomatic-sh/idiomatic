//! File-step input classification and ordinary input resolution.

use super::types::{BindAccum, CatalogFacts, FilledCandidate, PreparedAttempt};
use crate::bind::concepts::merge::service::{
    effective_cut, engine_supply, intern_crossings, relation_index, step_phase,
};
use crate::bind::concepts::merge::types::{EngineSupply, StepPhase};
use crate::bind::types::{BindLanguage, InputSource, TreeNeed};
use crate::load::service::{PlannedEntry, load_refusal, planned_rule};
use crate::load::types::{Programs, RuleRefusal, Supply};
use ryo_operators::{HostedNumber, OperatorCall, RelationInput};
use ryo_plan::{
    BindingSlice, Plan, PlannedRule, RelationSource, RuleCut, RuleEmit, RuleSlice, WorkerRule,
};
use ryo_relations::{FactForm, Relation, RelationName, RowScope, TreeReading};
use ryo_symbols::Intern;
use ryo_table::Count;

/// Whether one tree capability is required by a binding's file steps.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NeedState {
    /// Not needed by any selected file step.
    Unneeded,
    /// Needed by at least one selected file step.
    Needed,
}

/// Accumulator for one binding's file-step classification.
struct StepScan {
    /// Filled relation candidates.
    filled: Vec<FilledCandidate>,
    /// Declared relation names read.
    declared: Vec<RelationName>,
    /// Hosted relation numbers read.
    hosted: Vec<HostedNumber>,
    /// Whether any base step requires node fields.
    fields: NeedState,
    /// Whether any step renders syntax text.
    render: NeedState,
    /// Whether any base step requires token or node words.
    words: NeedState,
}

/// Build canonical deduplicated tree needs from the scanned flags.
fn collect_tree_needs(scan: &StepScan) -> Box<[TreeNeed]> {
    let mut needs = Vec::new();
    if scan.fields == NeedState::Needed {
        needs.push(TreeNeed::Fields);
    }
    if scan.render == NeedState::Needed {
        needs.push(TreeNeed::Render);
    }
    if scan.words == NeedState::Needed {
        needs.push(TreeNeed::Words);
    }
    needs.into_boxed_slice()
}

/// Classify one ordinary unaliased catalog base against its catalog facts and language supplies.
fn classify_catalog_base(
    facts: &CatalogFacts,
    language: BindLanguage<'_>,
    input: RelationInput,
    relation: Relation,
    name: &RelationName,
    inputs: &mut [InputSource],
    scan: &mut StepScan,
) -> Result<(), RuleRefusal> {
    let index = usize::from(relation_index(input));
    if facts.scope == RowScope::Project {
        return Err(RuleRefusal::ProjectFacts { name: name.clone() });
    }
    match facts.reading {
        TreeReading::Nodes | TreeReading::TokenLinks => scan.words = NeedState::Needed,
        TreeReading::Edges => scan.fields = NeedState::Needed,
        TreeReading::Places | TreeReading::Filled => {}
    }
    if engine_supply(relation) == EngineSupply::Filesystem {
        if let Some(slot) = inputs.get_mut(index) {
            *slot = InputSource::Filled(relation);
        }
        if !scan.filled.iter().any(|entry| entry.relation == relation) {
            scan.filled.push(FilledCandidate { input, relation });
        }
        return Ok(());
    }
    let is_filled = match language {
        BindLanguage::Unclaimed => matches!(facts.form, FactForm::Filled { .. }),
        BindLanguage::Claimed(linked) => {
            let supply = linked
                .supplies
                .iter()
                .find(|entry| entry.relation == relation)
                .map(|entry| entry.supply);
            match supply {
                Some(Supply::Embedded) => false,
                Some(Supply::Filled) => true,
                Some(Supply::Tree | Supply::Unavailable) | None => {
                    matches!(facts.form, FactForm::Filled { .. })
                }
            }
        }
    };
    if is_filled {
        if let Some(slot) = inputs.get_mut(index) {
            *slot = InputSource::Filled(relation);
        }
        if !scan.filled.iter().any(|entry| entry.relation == relation) {
            scan.filled.push(FilledCandidate { input, relation });
        }
    } else if let Some(slot) = inputs.get_mut(index) {
        *slot = InputSource::Absent;
    } else {
        // Input index outside the plan's relation table requires no slot update.
    }
    Ok(())
}

/// Classify one base operator call within a selected file step.
fn scan_base_step(
    plan: &Plan,
    worker: &WorkerRule,
    language: BindLanguage<'_>,
    input: RelationInput,
    inputs: &mut [InputSource],
    scan: &mut StepScan,
    lookup: &impl Fn(Relation) -> CatalogFacts,
) -> Result<(), RuleRefusal> {
    let input_index = usize::from(relation_index(input));
    let Some(plan_rel) = plan.relations.get(input_index) else {
        return Err(RuleRefusal::NoEngineSchema);
    };
    if let RelationSource::Hosted(number) = plan_rel.source {
        if !scan.hosted.contains(&number) {
            scan.hosted.push(number);
        }
        if let Some(slot) = inputs.get_mut(input_index) {
            *slot = InputSource::Hosted(number);
        }
        return Ok(());
    }
    if worker.given.iter().any(|given| given.relation == input) {
        return Ok(());
    }
    match plan_rel.source {
        RelationSource::Hosted(_) | RelationSource::Observation(_) => Ok(()),
        RelationSource::Declared => {
            let declared_by_language = match language {
                BindLanguage::Unclaimed => false,
                BindLanguage::Claimed(linked) => linked
                    .declares
                    .iter()
                    .any(|declared| declared.name == plan_rel.name),
            };
            if !declared_by_language {
                return Err(RuleRefusal::UnknownRelation {
                    name: plan_rel.name.clone(),
                });
            }
            if !scan.declared.contains(&plan_rel.name) {
                scan.declared.push(plan_rel.name.clone());
            }
            if let Some(slot) = inputs.get_mut(input_index) {
                *slot = InputSource::Named(plan_rel.name.clone());
            }
            Ok(())
        }
        RelationSource::Catalog(relation) => {
            let facts = lookup(relation);
            classify_catalog_base(
                &facts,
                language,
                input,
                relation,
                &plan_rel.name,
                inputs,
                scan,
            )
        }
    }
}

/// Scan the selected file steps of one binding and classify its inputs.
fn scan_binding_steps(
    plan: &Plan,
    planned: &PlannedRule,
    worker: &WorkerRule,
    cut: &RuleCut,
    language: BindLanguage<'_>,
    inputs: &mut [InputSource],
    lookup: &impl Fn(Relation) -> CatalogFacts,
) -> Result<StepScan, RuleRefusal> {
    let mut scan = StepScan {
        filled: Vec::new(),
        declared: Vec::new(),
        hosted: Vec::new(),
        fields: NeedState::Unneeded,
        render: NeedState::Unneeded,
        words: NeedState::Unneeded,
    };

    for (step_index, call) in planned.steps.iter().enumerate() {
        if step_phase(planned, cut, worker.slice, Count::from(step_index)) != StepPhase::File {
            continue;
        }
        match call {
            OperatorCall::RenderSyntax(_) | OperatorCall::FitsRendered(_) => {
                scan.render = NeedState::Needed;
            }
            OperatorCall::Base(input) => {
                scan_base_step(plan, worker, language, *input, inputs, &mut scan, lookup)?;
            }
            OperatorCall::Antijoin(_)
            | OperatorCall::AsOf(_)
            | OperatorCall::Axis(_)
            | OperatorCall::Capture(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Difference(_)
            | OperatorCall::Extend(_)
            | OperatorCall::Follow(_)
            | OperatorCall::GroupCount(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Intersection(_)
            | OperatorCall::Order(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::Project(_)
            | OperatorCall::Rank(_)
            | OperatorCall::Replace(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Select(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Union(_)
            | OperatorCall::Words(_)
            | OperatorCall::Worklist(_) => {}
        }
    }
    Ok(scan)
}

/// Populate `inputs` for ordinary relations not visited in file steps (including project-scope catalog inputs).
pub(crate) fn fill_remaining_ordinary_inputs(
    plan: &Plan,
    language: BindLanguage<'_>,
    inputs: &mut [InputSource],
    scope_of: &impl Fn(Relation) -> RowScope,
) {
    for (index, relation) in plan.relations.iter().enumerate() {
        let Some(slot) = inputs.get_mut(index) else {
            continue;
        };
        if !matches!(slot, InputSource::Absent) {
            continue;
        }
        match relation.source {
            RelationSource::Hosted(number) => *slot = InputSource::Hosted(number),
            RelationSource::Declared => {
                if let BindLanguage::Claimed(linked) = language
                    && linked
                        .declares
                        .iter()
                        .any(|declared| declared.name == relation.name)
                {
                    *slot = InputSource::Named(relation.name.clone());
                }
            }
            RelationSource::Catalog(rel) => {
                if scope_of(rel) == RowScope::Project {
                    *slot = InputSource::Project(relation.name.clone());
                }
            }
            RelationSource::Observation(_) => {}
        }
    }
}

/// Classify a single requested binding before merging surviving bindings.
pub(crate) fn classify_binding<'a>(
    programs: &'a Programs,
    worker: &WorkerRule,
    language: BindLanguage<'_>,
    words: &mut impl Intern,
    accum: &mut BindAccum<'a>,
    lookup: &impl Fn(Relation) -> CatalogFacts,
) -> Result<PreparedAttempt, RuleRefusal> {
    if let Some(refusal) = load_refusal(programs, worker.rule) {
        return Err(refusal.clone());
    }
    let Some(PlannedEntry {
        plan,
        rule: planned,
    }) = planned_rule(programs, worker.rule)
    else {
        return Err(RuleRefusal::NoEngineSchema);
    };
    if accum.merge_plan.is_none() {
        accum.merge_plan = Some(plan);
        accum
            .inputs
            .resize(plan.relations.len(), InputSource::Absent);
    }
    let RuleEmit::Written(emit_info) = &planned.emit else {
        return Err(RuleRefusal::Plan(ryo_plan::PlanError::MissingEmit));
    };
    if worker.slice == BindingSlice::FileSlice && !matches!(planned.slice, RuleSlice::Sliced(_)) {
        return Err(RuleRefusal::NoEngineSchema);
    }
    let cut = effective_cut(planned, worker.slice);
    let scan = scan_binding_steps(
        plan,
        planned,
        worker,
        &cut,
        language,
        &mut accum.inputs,
        lookup,
    )?;
    let tree = collect_tree_needs(&scan);
    let crossings = intern_crossings(&cut, words);
    Ok(PreparedAttempt {
        rule: worker.rule,
        binding: worker.binding,
        cut,
        emit: emit_info.clone(),
        filled: scan.filled,
        declared: scan.declared,
        tree,
        hosted: scan.hosted,
        crossings,
    })
}
