//! Merging prepared bindings, step-phase classification, crossing key interning, and entry publishing.

use super::types::{BindingSlot, EngineSupply, StepPhase};
use crate::bind::concepts::classification::types::{
    BindStepReach, FilledCandidate, PreparedAttempt,
};
use crate::bind::types::{
    BindEntry, BoundCrossing, BoundEmit, BoundKey, BoundRule, FilledRead, RuleReads, TreeNeed,
};
use crate::load::types::{CompactPlannedRule, RuleRefusal};
use ryo_operators::{
    ColumnSet, Demand, OperatorFault, PlanNodeId, PreparedProgram, RelationInput, RuleOrdinal,
    StepScope,
};
use ryo_plan::{BindingSlice, PlanEmit, RuleCut, RuleSlice, StepNodes};
use ryo_relations::Relation;
use ryo_symbols::Intern;
use ryo_table::{ColumnNumber, Count, NameText};
use std::collections::HashMap;
use std::sync::Arc;

/// Convert a [`RelationInput`] into a slice index.
pub(crate) fn relation_index(input: RelationInput) -> Count {
    Count::from(usize::try_from(u32::from(input)).unwrap_or(usize::MAX))
}

/// Classify whether a catalog relation is supplied directly by the filesystem engine.
pub(crate) const fn engine_supply(relation: Relation) -> EngineSupply {
    if matches!(
        relation,
        Relation::FilesystemFile
            | Relation::FilesystemExecutable
            | Relation::FilesystemReadFailure
            | Relation::FilesystemLineCount
            | Relation::FilesystemLine
    ) {
        EngineSupply::Filesystem
    } else {
        EngineSupply::LanguageOrCatalog
    }
}

/// Resolve the effective cut for a binding given its selected slice.
pub(crate) fn effective_cut(planned: &CompactPlannedRule, slice: BindingSlice) -> RuleCut {
    match slice {
        BindingSlice::Ordinary => planned.cut.clone(),
        BindingSlice::FileSlice => RuleCut::FileLocal,
    }
}

/// Classify whether a step runs in the file phase under the selected cut and slice.
pub(crate) fn step_phase(
    planned: &CompactPlannedRule,
    cut: &RuleCut,
    slice: BindingSlice,
    step_index: Count,
) -> StepPhase {
    let index = usize::from(step_index);
    let scope = match slice {
        BindingSlice::FileSlice => match &planned.slice {
            RuleSlice::Sliced(file_slice) => file_slice
                .steps
                .get(index)
                .copied()
                .unwrap_or(StepScope::PerFile),
            RuleSlice::Unsliced => planned
                .scopes
                .get(index)
                .copied()
                .unwrap_or(StepScope::PerFile),
        },
        BindingSlice::Ordinary => match cut {
            RuleCut::ProjectOnly => StepScope::CrossFile,
            RuleCut::FileLocal => planned
                .scopes
                .get(index)
                .copied()
                .unwrap_or(StepScope::PerFile),
            RuleCut::Split(split) => split
                .steps
                .get(index)
                .or_else(|| planned.scopes.get(index))
                .copied()
                .unwrap_or(StepScope::PerFile),
        },
    };
    match scope {
        StepScope::PerFile => StepPhase::File,
        StepScope::CrossFile => StepPhase::Closed,
    }
}

/// Intern every crossing key of a split cut into the lent owner dictionary.
pub(crate) fn intern_crossings(cut: &RuleCut, words: &mut impl Intern) -> Box<[BoundCrossing]> {
    match cut {
        RuleCut::FileLocal | RuleCut::ProjectOnly => Box::new([]),
        RuleCut::Split(split) => split
            .crossing
            .iter()
            .map(|crossing| BoundCrossing {
                keys: crossing
                    .keys
                    .iter()
                    .map(|key| BoundKey {
                        column: key.column,
                        word: words.intern(ryo_plan::partition::service::bytes(&key.text)),
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Resolve the emit key column numbers from the merged prepared program when keys are written.
fn resolve_emit_keys(
    prepared: &PreparedProgram,
    emit_node: PlanNodeId,
    emit_info: &PlanEmit,
) -> Result<Box<[ColumnNumber]>, RuleRefusal> {
    if emit_info.key.is_empty() {
        return Ok(Box::new([]));
    }
    let shape = ryo_operators::prepare::service::shape(prepared, emit_node);
    if ryo_table::table::service::columns(shape).is_empty() {
        return Ok(Box::new([]));
    }
    let mut keys = Vec::with_capacity(emit_info.key.len());
    for column in &emit_info.key {
        let number =
            ryo_table::table::service::column_number(shape, NameText::from(column.as_ref()))
                .map_err(|_missing| RuleRefusal::NoEngineSchema)?;
        keys.push(number);
    }
    Ok(keys.into_boxed_slice())
}

/// Resolve demands for each filled relation candidate from the prepared merged program,
/// optionally filtering by gate vs tail [`BindStepReach`].
fn resolve_filled_reads(
    prepared: &PreparedProgram,
    dense: RuleOrdinal,
    candidates: &[FilledCandidate],
    target_reach: Option<BindStepReach>,
) -> Box<[FilledRead]> {
    let demands = ryo_operators::prepare::service::rule_demands(prepared, dense);
    candidates
        .iter()
        .filter(|candidate| target_reach.is_none_or(|reach| candidate.reach == reach))
        .map(|candidate| {
            let demand = demands
                .iter()
                .find(|entry| entry.input == candidate.input)
                .map_or_else(
                    || Demand::Columns(ColumnSet(Box::new([]))),
                    |entry| entry.demand.clone(),
                );
            FilledRead {
                relation: candidate.relation,
                demand,
            }
        })
        .collect()
}

/// Owned gate-vs-tail split emitted only when a binding actually defers tail reads.
pub(crate) struct PublishedTailSplit {
    /// Filled catalog relations on gate-required paths.
    pub gate_filled: Box<[FilledRead]>,
    /// Filled catalog relations read only on deferred tail paths.
    pub tail_filled: Box<[FilledRead]>,
    /// Tree needs on gate-required paths.
    pub gate_tree: Box<[TreeNeed]>,
    /// Tree needs read only on deferred tail paths.
    pub tail_tree: Box<[TreeNeed]>,
}

/// One published binding entry paired with its optional sparse gate-vs-tail split.
pub(crate) struct PublishedEntry {
    /// Public bind entry (accepted `BoundRule` or retained refusal).
    pub entry: BindEntry,
    /// Present only when this binding has at least one deferred tail-only filled relation or tree need.
    pub tail_split: Option<PublishedTailSplit>,
}

/// Builds one [`PublishedEntry`] for an attempted binding against the merged prepared program.
fn publish_one_attempt(
    attempt: PreparedAttempt,
    dense_ordinal: RuleOrdinal,
    merged: &Result<Arc<PreparedProgram>, OperatorFault>,
    partial_faults: &HashMap<RuleOrdinal, OperatorFault>,
    nodes: &StepNodes,
) -> PublishedEntry {
    let outcome = match merged {
        Err(global_fault) => Err(RuleRefusal::Operator(global_fault.clone())),
        Ok(program) => {
            if let Some(fault) = partial_faults.get(&dense_ordinal) {
                Err(RuleRefusal::Operator(fault.clone()))
            } else {
                let emit_node =
                    ryo_plan::lower::service::node(nodes, attempt.binding, attempt.emit.step);
                resolve_emit_keys(program, emit_node, &attempt.emit).map(|keys| {
                    let filled =
                        resolve_filled_reads(program, dense_ordinal, &attempt.filled, None);
                    let has_tail_filled = attempt
                        .filled
                        .iter()
                        .any(|cand| cand.reach == BindStepReach::Tail);
                    let tail_split =
                        (has_tail_filled || attempt.tail_tree_split.is_some()).then(|| {
                            let gate_filled = if has_tail_filled {
                                resolve_filled_reads(
                                    program,
                                    dense_ordinal,
                                    &attempt.filled,
                                    Some(BindStepReach::Gate),
                                )
                            } else {
                                filled.clone()
                            };
                            let tail_filled = if has_tail_filled {
                                resolve_filled_reads(
                                    program,
                                    dense_ordinal,
                                    &attempt.filled,
                                    Some(BindStepReach::Tail),
                                )
                            } else {
                                Box::new([])
                            };
                            let (gate_tree, tail_tree) = match attempt.tail_tree_split {
                                Some(split) => (split.gate_tree, split.tail_tree),
                                None => (attempt.tree.clone(), Box::<[TreeNeed]>::from([])),
                            };
                            PublishedTailSplit {
                                gate_filled,
                                tail_filled,
                                gate_tree,
                                tail_tree,
                            }
                        });
                    (
                        BoundRule {
                            emit: BoundEmit {
                                node: emit_node,
                                subject: attempt.emit.subject_column,
                                key: keys,
                            },
                            cut: attempt.cut,
                            reads: RuleReads {
                                filled,
                                declared: attempt.declared.into_boxed_slice(),
                                tree: attempt.tree,
                                hosted: attempt.hosted.into_boxed_slice(),
                            },
                            crossings: attempt.crossings,
                        },
                        tail_split,
                    )
                })
            }
        }
    };
    match outcome {
        Ok((rule, tail_split)) => PublishedEntry {
            entry: BindEntry {
                rule: attempt.rule,
                binding: attempt.binding,
                result: Ok(rule),
            },
            tail_split,
        },
        Err(refusal) => PublishedEntry {
            entry: BindEntry {
                rule: attempt.rule,
                binding: attempt.binding,
                result: Err(refusal),
            },
            tail_split: None,
        },
    }
}

/// Build the final ordered [`PublishedEntry`] list after merging and preparing attempted bindings.
pub(crate) fn publish_entries(
    slots: Vec<BindingSlot>,
    attempts: Vec<PreparedAttempt>,
    merged: &Result<Arc<PreparedProgram>, OperatorFault>,
    nodes: &StepNodes,
    dense_ordinals: Option<&[RuleOrdinal]>,
) -> Vec<PublishedEntry> {
    let mut partial_faults: HashMap<RuleOrdinal, OperatorFault> = HashMap::new();
    if let Ok(program) = merged {
        for fault in ryo_operators::prepare::service::refused(program) {
            let _entry = partial_faults
                .entry(fault.rule)
                .or_insert_with(|| fault.fault.clone());
        }
    }

    let mut attempt_results: Vec<Option<PublishedEntry>> = attempts
        .into_iter()
        .enumerate()
        .map(|(dense_index, attempt)| {
            let dense_ordinal = dense_ordinals
                .and_then(|ordinals| ordinals.get(dense_index).copied())
                .unwrap_or_else(|| {
                    RuleOrdinal::from(u32::try_from(dense_index).unwrap_or(u32::MAX))
                });
            Some(publish_one_attempt(
                attempt,
                dense_ordinal,
                merged,
                &partial_faults,
                nodes,
            ))
        })
        .collect();

    let mut published = Vec::with_capacity(slots.len());
    for slot in slots {
        let item = match slot {
            BindingSlot::Refused {
                rule,
                binding,
                refusal,
            } => PublishedEntry {
                entry: BindEntry {
                    rule,
                    binding,
                    result: Err(refusal),
                },
                tail_split: None,
            },
            BindingSlot::Attempted {
                dense,
                rule,
                binding,
            } => attempt_results
                .get_mut(usize::from(dense))
                .and_then(Option::take)
                .unwrap_or(PublishedEntry {
                    entry: BindEntry {
                        rule,
                        binding,
                        result: Err(RuleRefusal::NoEngineSchema),
                    },
                    tail_split: None,
                }),
        };
        published.push(item);
    }
    published
}
