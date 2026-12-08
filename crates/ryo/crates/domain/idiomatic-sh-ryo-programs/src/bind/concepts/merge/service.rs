//! Merging prepared bindings, step-phase classification, crossing key interning, and entry publishing.

use super::types::{BindingSlot, EngineSupply, StepPhase};
use crate::bind::concepts::classification::types::{FilledCandidate, PreparedAttempt};
use crate::bind::constants::{ACCEPTED, REFUSED};
use crate::bind::types::{
    BindEntry, BoundCrossing, BoundEmit, BoundKey, BoundRule, FilledRead, RuleReads,
};
use crate::load::types::{ProgramsPoint, RuleRefusal};
use instrumentation::Instruments;
use ryo_operators::{
    ColumnSet, Demand, OperatorFault, PlanNodeId, PreparedProgram, RelationInput, RuleOrdinal,
    StepScope,
};
use ryo_plan::{BindingSlice, PlanEmit, PlannedRule, RuleCut, RuleSlice, StepNodes};
use ryo_relations::Relation;
use ryo_symbols::Intern;
use ryo_table::{ColumnNumber, Count, NameText};
use std::collections::HashMap;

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
    ) {
        EngineSupply::Filesystem
    } else {
        EngineSupply::LanguageOrCatalog
    }
}

/// Resolve the effective cut for a binding given its selected slice.
pub(crate) fn effective_cut(planned: &PlannedRule, slice: BindingSlice) -> RuleCut {
    match slice {
        BindingSlice::Ordinary => planned.cut.clone(),
        BindingSlice::FileSlice => RuleCut::FileLocal,
    }
}

/// Classify whether a step runs in the file phase under the selected cut and slice.
pub(crate) fn step_phase(
    planned: &PlannedRule,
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

/// Resolve demands for each filled relation candidate from the prepared merged program.
fn resolve_filled_reads(
    prepared: &PreparedProgram,
    dense: RuleOrdinal,
    candidates: &[FilledCandidate],
) -> Box<[FilledRead]> {
    let demands = ryo_operators::prepare::service::rule_demands(prepared, dense);
    candidates
        .iter()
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

/// Build the final ordered [`BindEntry`] list after merging and preparing attempted bindings.
pub(crate) fn publish_entries<I>(
    instruments: &I,
    slots: Vec<BindingSlot>,
    attempts: Vec<PreparedAttempt>,
    merged: &Result<PreparedProgram, OperatorFault>,
    nodes: &StepNodes,
) -> Vec<BindEntry>
where
    I: Instruments,
{
    let mut partial_faults: HashMap<RuleOrdinal, OperatorFault> = HashMap::new();
    if let Ok(program) = merged {
        for fault in ryo_operators::prepare::service::refused(program) {
            let _entry = partial_faults
                .entry(fault.rule)
                .or_insert_with(|| fault.fault.clone());
        }
    }

    let mut attempt_results: Vec<Option<BindEntry>> = Vec::with_capacity(attempts.len());
    for (dense_index, attempt) in attempts.into_iter().enumerate() {
        let dense_ordinal = RuleOrdinal::from(u32::try_from(dense_index).unwrap_or(u32::MAX));
        let result = match merged {
            Err(global_fault) => Err(RuleRefusal::Operator(global_fault.clone())),
            Ok(program) => {
                if let Some(fault) = partial_faults.get(&dense_ordinal) {
                    Err(RuleRefusal::Operator(fault.clone()))
                } else {
                    let emit_node =
                        ryo_plan::lower::service::node(nodes, attempt.binding, attempt.emit.step);
                    resolve_emit_keys(program, emit_node, &attempt.emit).map(|keys| {
                        let filled = resolve_filled_reads(program, dense_ordinal, &attempt.filled);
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
                        }
                    })
                }
            }
        };
        attempt_results.push(Some(BindEntry {
            rule: attempt.rule,
            binding: attempt.binding,
            result,
        }));
    }

    let mut published = Vec::with_capacity(slots.len());
    for slot in slots {
        let entry = match slot {
            BindingSlot::Refused {
                rule,
                binding,
                refusal,
            } => BindEntry {
                rule,
                binding,
                result: Err(refusal),
            },
            BindingSlot::Attempted {
                dense,
                rule,
                binding,
            } => attempt_results
                .get_mut(usize::from(dense))
                .and_then(Option::take)
                .unwrap_or(BindEntry {
                    rule,
                    binding,
                    result: Err(RuleRefusal::NoEngineSchema),
                }),
        };
        let outcome = if entry.result.is_ok() {
            ACCEPTED
        } else {
            REFUSED
        };
        instruments.outcome(ProgramsPoint::BindRule.into(), outcome);
        published.push(entry);
    }
    published
}
