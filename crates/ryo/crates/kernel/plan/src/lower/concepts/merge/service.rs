//! Worker logical program merging, base projection, and materialization.

use crate::expansion::service::remap_call;
use crate::lower::concepts::bases::service::resolve_worker_base;
use crate::lower::concepts::bases::types::{
    CatalogBaseInfo, LogicalEmitRecord, LogicalSubjectRecord, MergedNode, OwnedDeclaration,
    OwnedInput,
};
use crate::lower::concepts::merge::types::{LogicalBuilder, MergedNodeKey, PreparedLogical};
use crate::lower::types::{BindingSlice, Plan, RuleEmit, WorkerRule};
use crate::partition::types::{RuleCut, RuleSlice};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{
    InputNumber, OperatorCall, PlanNodeId, RuleOrdinal, StepInputs, StepNumber, StepScope,
};
use ryo_relations::Relation;
use std::collections::BTreeMap;

/// Build the merged logical graph for `rules` over `plan`.
pub(crate) fn build_logical_plan<'p>(
    plan: &'p Plan,
    rules: &[WorkerRule],
    lookup_catalog: &impl Fn(Relation) -> CatalogBaseInfo,
    step_inputs: &impl Fn(&OperatorCall) -> StepInputs,
) -> PreparedLogical<'p> {
    let mut builder = LogicalBuilder {
        declarations: Vec::new(),
        declared_set: FxHashSet::default(),
        nodes: Vec::new(),
        node_index: FxHashMap::default(),
        bindings: BTreeMap::new(),
        emits: Vec::new(),
        subjects: Vec::new(),
    };
    for (dense_idx, worker_rule) in rules.iter().enumerate() {
        let dense_ordinal = RuleOrdinal::from(u32::try_from(dense_idx).unwrap_or(u32::MAX));
        merge_worker_rule(
            &mut builder,
            plan,
            dense_ordinal,
            worker_rule,
            lookup_catalog,
            step_inputs,
        );
    }
    PreparedLogical {
        declarations: builder.declarations,
        nodes: builder.nodes,
        bindings: builder.bindings,
        emits: builder.emits,
        subjects: builder.subjects,
    }
}

/// Merge one [`WorkerRule`] into `builder`.
fn merge_worker_rule<'p>(
    builder: &mut LogicalBuilder<'p>,
    plan: &'p Plan,
    dense_ordinal: RuleOrdinal,
    worker_rule: &WorkerRule,
    lookup_catalog: &impl Fn(Relation) -> CatalogBaseInfo,
    step_inputs: &impl Fn(&OperatorCall) -> StepInputs,
) {
    let Some(&plan_idx) = plan.indices.get(&worker_rule.rule) else {
        return;
    };
    let Some(planned) = plan.rules.get(usize::from(plan_idx)) else {
        return;
    };
    let step_scopes = match (worker_rule.slice, &planned.slice) {
        (BindingSlice::FileSlice, RuleSlice::Sliced(slice)) => slice.steps.as_slice(),
        (BindingSlice::Ordinary, RuleSlice::Unsliced | RuleSlice::Sliced(_))
        | (BindingSlice::FileSlice, RuleSlice::Unsliced) => planned.scopes.as_slice(),
    };
    let mut local_nodes: Vec<PlanNodeId> = Vec::with_capacity(planned.steps.len());

    for (step_idx, call) in planned.steps.iter().enumerate() {
        let scope = step_scopes
            .get(step_idx)
            .copied()
            .unwrap_or(StepScope::CrossFile);
        let inputs = if let OperatorCall::Base(rel_input) = call {
            let resolved = resolve_worker_base(plan, worker_rule, *rel_input, lookup_catalog);
            if builder.declared_set.insert(resolved.owned.clone()) {
                builder.declarations.push(OwnedDeclaration {
                    input: resolved.owned.clone(),
                    shape: resolved.shape,
                });
            }
            vec![resolved.owned]
        } else {
            step_inputs(call)
                .0
                .into_iter()
                .filter_map(|src| {
                    local_nodes
                        .get(usize::from(src))
                        .copied()
                        .map(OwnedInput::Node)
                })
                .collect()
        };
        let key = MergedNodeKey {
            call: remap_call(call, |_| StepNumber::from(0_usize)),
            inputs: inputs.clone(),
        };
        let node_id = if let Some(&existing) = builder.node_index.get(&key) {
            let existing_idx = usize::try_from(u32::from(existing)).unwrap_or(0);
            if scope == StepScope::PerFile
                && let Some(slot) = builder.nodes.get_mut(existing_idx)
            {
                slot.scope = StepScope::PerFile;
            }
            existing
        } else {
            let id = PlanNodeId::from(u32::try_from(builder.nodes.len()).unwrap_or(u32::MAX));
            builder.nodes.push(MergedNode {
                call,
                inputs,
                scope,
            });
            let _prev = builder.node_index.insert(key, id);
            id
        };
        local_nodes.push(node_id);
    }

    if let RuleCut::Split(cut) = &planned.cut {
        for (pos, crossing) in cut.crossing.iter().enumerate() {
            let frontier = OwnedInput::Frontier {
                rule: worker_rule.rule,
                input: InputNumber::from(pos),
            };
            if builder.declared_set.insert(frontier.clone()) {
                builder.declarations.push(OwnedDeclaration {
                    input: frontier,
                    shape: crossing.shape.clone(),
                });
            }
            if let Some(&mapped_node) = local_nodes.get(usize::from(crossing.step)) {
                builder.subjects.push(LogicalSubjectRecord {
                    node: mapped_node,
                    subject: crossing.subject,
                });
            }
        }
    }

    if let RuleEmit::Written(written) = &planned.emit
        && let Some(&mapped_node) = local_nodes.get(usize::from(written.step))
    {
        builder.emits.push(LogicalEmitRecord {
            rule: dense_ordinal,
            node: mapped_node,
            subject_column: written.subject_column,
        });
    }

    drop(builder.bindings.insert(worker_rule.binding, local_nodes));
}
