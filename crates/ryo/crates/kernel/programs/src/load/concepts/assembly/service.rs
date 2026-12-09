//! Dictionary seeding, single-rule own-plan preparation, and `Programs` assembly.

use super::types::{AssembledLoad, OwnPlanBuild};
use crate::load::concepts::admission::service::{
    compute_admission, compute_coverage, relation_index,
};
use crate::load::concepts::catalog_parse::types::ParsedLoad;
use crate::load::constants::{EMPTY_BYTES, LINK_WORDS};
use crate::load::types::{
    AdmittedRule, LayoutUse, LoadEntry, ProgramBase, RefusedRule, RuleRefusal,
};
use ryo_operators::{OperatorCall, RuleOrdinal, StepNumber};
use ryo_plan::{
    BindingNumber, BindingSlice, Plan, PlanEmit, PlanError, PlannedRule, RelationSource, RuleEmit,
    RuleRole, RuleSlice, WorkerRule,
};
use ryo_relations::{DeclaredTerm, HostedRelation};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, TextBytes, TextId};
use ryo_table::Count;
use std::collections::HashMap;

/// Seeded load dictionary and its reserved empty-spelling absent sentinel.
struct SeededWords {
    /// Writable load dictionary ready for single-rule preparation.
    dictionary: Dictionary,
    /// Reserved empty-spelling NULL identity.
    absent: TextId,
}

/// Seed the load dictionary with ordinary empty, link words, declared terms, and the absent sentinel.
fn seed_dictionary(declared_terms: impl Iterator<Item = DeclaredTerm>) -> SeededWords {
    let mut dictionary = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let _empty = dictionary.intern(TextBytes::from(EMPTY_BYTES));
    for word in LINK_WORDS {
        let _link = dictionary.intern(TextBytes::from(word));
    }
    for term in declared_terms {
        let spelling: &str = term.text.into();
        let _word = dictionary.intern(TextBytes::from(spelling.as_bytes()));
    }
    let absent = dictionary.reserve(TextBytes::from(EMPTY_BYTES));
    SeededWords { dictionary, absent }
}

/// Build the single-rule worker descriptor used to prepare a rule's own plan.
fn own_plan_worker(rule: RuleOrdinal) -> WorkerRule {
    WorkerRule {
        rule,
        given: Vec::new(),
        binding: BindingNumber(Count::from(0_usize)),
        slice: BindingSlice::Ordinary,
    }
}

/// Derive bases, hosted declarations, admission, and coverage for a prepared own-plan rule.
fn admit_single_rule(
    plan: &Plan,
    planned: &PlannedRule,
    emit_info: &PlanEmit,
    hosted_declarations: &[HostedRelation],
    build: OwnPlanBuild,
) -> Result<AdmittedRule, RuleRefusal> {
    let own_binding = BindingNumber(Count::from(0_usize));
    let prepared_program = build.prepared.map_err(RuleRefusal::Operator)?;
    let refused_nodes = ryo_operators::prepare::service::refused(&prepared_program);
    if !refused_nodes.is_empty() {
        let zero = RuleOrdinal::from(0_u32);
        let chosen = refused_nodes
            .iter()
            .find(|fault| fault.rule == zero)
            .or_else(|| refused_nodes.first());
        if let Some(fault) = chosen {
            return Err(RuleRefusal::Operator(fault.fault.clone()));
        }
    }

    let mut rule_bases = Vec::new();
    let mut rule_hosted = Vec::new();
    for (step_index, call) in planned.steps.iter().enumerate() {
        if let OperatorCall::Base(input) = call
            && let Some(relation) = plan.relations.get(usize::from(relation_index(*input)))
        {
            let node = ryo_plan::lower::service::node(
                &build.nodes,
                own_binding,
                StepNumber::from(step_index),
            );
            rule_bases.push(ProgramBase {
                name: relation.name.clone(),
                node,
            });
            if let RelationSource::Hosted(number) = relation.source
                && !rule_hosted.contains(&number)
            {
                rule_hosted.push(number);
            }
        }
    }

    let rule_admission = compute_admission(plan, planned, &rule_hosted, hosted_declarations);
    let mut coverages = vec![(
        BindingSlice::Ordinary,
        compute_coverage(plan, planned, emit_info, &planned.scopes),
    )];
    if rule_admission.layout == LayoutUse::Proved
        && let RuleSlice::Sliced(slice) = &planned.slice
    {
        coverages.push((
            BindingSlice::FileSlice,
            compute_coverage(plan, planned, emit_info, &slice.steps),
        ));
    }

    Ok(AdmittedRule {
        plan: prepared_program,
        bases: rule_bases.into_boxed_slice(),
        hosted: rule_hosted.into_boxed_slice(),
        admission: rule_admission,
        coverage: coverages,
    })
}

/// Assemble the frozen dictionary, catalogs, entries, and refusals from a lowered plan.
pub(crate) fn assemble_load(
    plan: Plan,
    parsed: &ParsedLoad,
    hosted_declarations: &[HostedRelation],
    declared_terms: impl Iterator<Item = DeclaredTerm>,
    build_own_plan: &impl Fn(&Plan, &WorkerRule, &mut Dictionary) -> OwnPlanBuild,
) -> AssembledLoad {
    let mut seeded = seed_dictionary(declared_terms);
    let mut unplanned_by_rule: HashMap<RuleOrdinal, PlanError> = HashMap::new();
    for unplanned in &plan.unplanned {
        let _prev = unplanned_by_rule.insert(unplanned.rule, unplanned.reason.clone());
    }

    let mut entries = Vec::with_capacity(parsed.order.len());
    let mut refused = Vec::new();

    for item in &parsed.order {
        if item.role == RuleRole::Observed {
            continue;
        }
        let outcome = if let Some(pre) = parsed.pre_refused.get(&item.ordinal) {
            Err(pre.clone())
        } else if let Some(reason) = unplanned_by_rule.get(&item.ordinal) {
            Err(RuleRefusal::Plan(reason.clone()))
        } else if let Some(&plan_pos) = plan.indices.get(&item.ordinal)
            && let Some(planned) = plan.rules.get(usize::from(plan_pos))
        {
            match &planned.emit {
                RuleEmit::Unwritten => Err(RuleRefusal::Plan(PlanError::MissingEmit)),
                RuleEmit::Written(emit_info) => {
                    let worker = own_plan_worker(planned.rule);
                    let build = build_own_plan(&plan, &worker, &mut seeded.dictionary);
                    admit_single_rule(&plan, planned, emit_info, hosted_declarations, build)
                }
            }
        } else {
            Err(RuleRefusal::Plan(PlanError::MissingEmit))
        };

        if let Err(refusal) = &outcome {
            refused.push(RefusedRule {
                rule: item.ordinal,
                refusal: refusal.clone(),
            });
        }
        entries.push(LoadEntry {
            rule: item.ordinal,
            result: outcome,
        });
    }

    let frozen = ryo_symbols::intern::service::freeze(seeded.dictionary);
    let catalogs = vec![plan];
    AssembledLoad {
        symbols: frozen,
        absent: seeded.absent,
        catalogs,
        entries,
        refused,
    }
}
