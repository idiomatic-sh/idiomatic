//! Pure dictionary seeding, shared-plan worker building, and per-rule admission helpers.

use super::types::{
    AssembledEntry, CandidateSlot, ClassifiedCandidates, PreparedRuleAdmission, SharedPlanBuild,
    SliceRuleCoverage,
};
use crate::load::concepts::admission::service::{
    compute_admission, compute_coverage, relation_index,
};
use crate::load::concepts::catalog_parse::types::ParsedLoad;
use crate::load::constants::{EMPTY_BYTES, LINK_WORDS};
use crate::load::types::{AdmittedRecord, LayoutUse, ProgramBase, RuleRefusal};
use ryo_operators::{
    OperatorCall, OperatorFault, PlanNodeId, PreparedProgram, RuleOrdinal, StepNumber,
};
use ryo_plan::{
    BindingNumber, BindingSlice, Crossing, Cut, Plan, PlanEmit, PlanError, PlannedRule,
    RelationSource, RuleCut, RuleEmit, RuleRole, RuleSlice, StepNodes, WorkerRule,
};
use ryo_relations::{DeclaredTerm, HostedRelation};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, TextBytes, TextId};
use ryo_table::Count;
use std::collections::HashMap;
use std::sync::Arc;

/// Seeded load dictionary and its reserved empty-spelling absent sentinel.
pub(crate) struct SeededWords {
    /// Writable load dictionary ready for shared-plan preparation.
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

/// Build the worker descriptor used to include a rule in the load's shared prepared graph.
pub(crate) fn shared_plan_worker(rule: RuleOrdinal, binding: BindingNumber) -> WorkerRule {
    WorkerRule {
        rule,
        given: Vec::new(),
        binding,
        slice: BindingSlice::Ordinary,
    }
}

/// Convert a prepared graph [`PlanNodeId`] into a [`StepNumber`] index for `PlanEmit` and `Crossing`.
fn node_to_step(node: PlanNodeId) -> StepNumber {
    StepNumber::from(usize::try_from(u32::from(node)).unwrap_or(usize::MAX))
}

/// Remap split crossing step addresses from rule-local steps into the shared prepared graph.
fn remap_cut(cut: &RuleCut, nodes: &StepNodes, binding: BindingNumber) -> RuleCut {
    match cut {
        RuleCut::FileLocal => RuleCut::FileLocal,
        RuleCut::ProjectOnly => RuleCut::ProjectOnly,
        RuleCut::Split(split) => RuleCut::Split(Cut {
            steps: split.steps.clone(),
            crossing: split
                .crossing
                .iter()
                .map(|crossing| {
                    let mapped = ryo_plan::lower::service::node(nodes, binding, crossing.step);
                    Crossing {
                        step: node_to_step(mapped),
                        columns: crossing.columns.clone(),
                        keys: crossing.keys.clone(),
                        bound: crossing.bound.clone(),
                        subject: crossing.subject,
                        shape: crossing.shape.clone(),
                    }
                })
                .collect(),
            emit: split.emit,
        }),
    }
}

/// Derive per-rule bases, hosted declarations, admission, coverage, remapped emit, and remapped
/// cut for one rule sharing `shared_plan`.
pub(crate) fn admit_shared_rule(
    plan: &Plan,
    planned: &PlannedRule,
    emit_info: &PlanEmit,
    hosted_declarations: &[HostedRelation],
    shared_plan: &Arc<PreparedProgram>,
    nodes: &StepNodes,
    binding: BindingNumber,
) -> PreparedRuleAdmission {
    let mut rule_bases = Vec::new();
    let mut rule_hosted = Vec::new();
    for (step_index, call) in planned.steps.iter().enumerate() {
        if let OperatorCall::Base(input) = call
            && let Some(relation) = plan.relations.get(usize::from(relation_index(*input)))
        {
            let node = ryo_plan::lower::service::node(nodes, binding, StepNumber::from(step_index));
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
    let mut coverages = vec![SliceRuleCoverage {
        slice: BindingSlice::Ordinary,
        coverage: compute_coverage(plan, planned, emit_info, &planned.scopes),
    }];
    if rule_admission.layout == LayoutUse::Proved
        && let RuleSlice::Sliced(slice) = &planned.slice
    {
        coverages.push(SliceRuleCoverage {
            slice: BindingSlice::FileSlice,
            coverage: compute_coverage(plan, planned, emit_info, &slice.steps),
        });
    }

    let mapped_emit_node = ryo_plan::lower::service::node(nodes, binding, emit_info.step);
    let mapped_emit = PlanEmit {
        step: node_to_step(mapped_emit_node),
        subject: emit_info.subject.clone(),
        key: emit_info.key.clone(),
        subject_column: emit_info.subject_column,
    };
    let mapped_cut = remap_cut(&planned.cut, nodes, binding);

    PreparedRuleAdmission {
        record: AdmittedRecord {
            plan: Arc::clone(shared_plan),
            bases: rule_bases.into_boxed_slice(),
            hosted: rule_hosted.into_boxed_slice(),
            admission: rule_admission,
            cut: Some(mapped_cut),
        },
        coverage: coverages,
        emit: mapped_emit,
    }
}

/// Partition non-observed rules in request order into pre-refused slots and shared-plan workers.
pub(crate) fn classify_load_candidates(
    plan: &Plan,
    parsed: &ParsedLoad,
    unplanned_by_rule: &HashMap<RuleOrdinal, PlanError>,
) -> ClassifiedCandidates {
    let mut slots = Vec::with_capacity(parsed.order.len());
    let mut workers = Vec::new();
    for item in &parsed.order {
        if item.role == RuleRole::Observed {
            continue;
        }
        if let Some(pre) = parsed.pre_refused.get(&item.ordinal) {
            slots.push(CandidateSlot::Refused {
                rule: item.ordinal,
                refusal: pre.clone(),
            });
        } else if let Some(reason) = unplanned_by_rule.get(&item.ordinal) {
            slots.push(CandidateSlot::Refused {
                rule: item.ordinal,
                refusal: RuleRefusal::Plan(reason.clone()),
            });
        } else if let Some(&plan_pos) = plan.indices.get(&item.ordinal)
            && let Some(planned) = plan.rules.get(usize::from(plan_pos))
        {
            match &planned.emit {
                RuleEmit::Unwritten => slots.push(CandidateSlot::Refused {
                    rule: item.ordinal,
                    refusal: RuleRefusal::Plan(PlanError::MissingEmit),
                }),
                RuleEmit::Written(_) => {
                    let dense = Count::from(workers.len());
                    workers.push(shared_plan_worker(planned.rule, BindingNumber(dense)));
                    slots.push(CandidateSlot::Ready {
                        rule: item.ordinal,
                        plan_pos,
                        dense,
                    });
                }
            }
        } else {
            slots.push(CandidateSlot::Refused {
                rule: item.ordinal,
                refusal: RuleRefusal::Plan(PlanError::MissingEmit),
            });
        }
    }
    ClassifiedCandidates { slots, workers }
}

/// Resolve one classified [`CandidateSlot`] against the shared prepared graph and partial faults.
pub(crate) fn resolve_candidate_slot(
    plan: &Plan,
    hosted_declarations: &[HostedRelation],
    shared_build: Option<&SharedPlanBuild>,
    refused_by_dense: &HashMap<RuleOrdinal, OperatorFault>,
    slot: CandidateSlot,
) -> AssembledEntry {
    match slot {
        CandidateSlot::Refused { rule, refusal } => AssembledEntry {
            rule,
            result: Err(refusal),
        },
        CandidateSlot::Ready {
            rule,
            plan_pos,
            dense,
        } => {
            let result = match (shared_build, plan.rules.get(usize::from(plan_pos))) {
                (Some(build), Some(planned)) => match (&build.prepared, &planned.emit) {
                    (Err(fault), _) => Err(RuleRefusal::Operator(fault.clone())),
                    (Ok(shared_plan), RuleEmit::Written(emit_info)) => {
                        let dense_ordinal = RuleOrdinal::from(
                            u32::try_from(usize::from(dense)).unwrap_or(u32::MAX),
                        );
                        if let Some(fault) = refused_by_dense.get(&dense_ordinal) {
                            Err(RuleRefusal::Operator(fault.clone()))
                        } else {
                            Ok(admit_shared_rule(
                                plan,
                                planned,
                                emit_info,
                                hosted_declarations,
                                shared_plan,
                                &build.nodes,
                                BindingNumber(dense),
                            ))
                        }
                    }
                    (Ok(_), RuleEmit::Unwritten) => Err(RuleRefusal::Plan(PlanError::MissingEmit)),
                },
                _ => Err(RuleRefusal::Plan(PlanError::MissingEmit)),
            };
            AssembledEntry { rule, result }
        }
    }
}
