//! Pure dictionary seeding, single-rule worker building, and own-plan admission helpers.

use super::types::OwnPlanBuild;
use crate::load::concepts::admission::service::{
    compute_admission, compute_coverage, relation_index,
};
use crate::load::constants::{EMPTY_BYTES, LINK_WORDS};
use crate::load::types::{AdmittedRule, LayoutUse, ProgramBase, RuleRefusal};
use ryo_operators::{OperatorCall, RuleOrdinal, StepNumber};
use ryo_plan::{
    BindingNumber, BindingSlice, Plan, PlanEmit, PlannedRule, RelationSource, RuleSlice, WorkerRule,
};
use ryo_relations::{DeclaredTerm, HostedRelation};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, TextBytes, TextId};
use ryo_table::Count;

/// Seeded load dictionary and its reserved empty-spelling absent sentinel.
pub(crate) struct SeededWords {
    /// Writable load dictionary ready for single-rule preparation.
    pub dictionary: Dictionary,
    /// Reserved empty-spelling NULL identity.
    pub absent: TextId,
}

/// Seed the load dictionary with ordinary empty, link words, declared terms, and the absent sentinel.
pub(crate) fn seed_dictionary(declared_terms: impl Iterator<Item = DeclaredTerm>) -> SeededWords {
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
pub(crate) fn own_plan_worker(rule: RuleOrdinal) -> WorkerRule {
    WorkerRule {
        rule,
        given: Vec::new(),
        binding: BindingNumber(Count::from(0_usize)),
        slice: BindingSlice::Ordinary,
    }
}

/// Derive bases, hosted declarations, admission, and coverage for a prepared own-plan rule.
pub(crate) fn admit_single_rule(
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
                input: *input,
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
