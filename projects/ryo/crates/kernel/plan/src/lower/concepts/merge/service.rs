//! Pure helpers for worker logical program merging, node interning, and frontier/emit recording.

use crate::lower::concepts::bases::types::{
    LogicalEmitRecord, LogicalSubjectRecord, MergedNode, NodeCall, OwnedDeclaration, OwnedInput,
};
use crate::lower::concepts::canonical::service::{
    canonicalize_call_for_key, canonicalize_stored_call,
};
use crate::lower::concepts::merge::types::{LogicalBuilder, MergedNodeKey, PreparedLogical};
use crate::lower::types::{BindingSlice, PlannedRule, RuleEmit, WorkerRule};
use crate::partition::types::{RuleCut, RuleSlice};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{InputNumber, OperatorCall, PlanNodeId, RuleOrdinal, StepScope};
use std::collections::BTreeMap;

/// Construct an empty [`LogicalBuilder`].
pub(crate) fn new_logical_builder<'p>() -> LogicalBuilder<'p> {
    LogicalBuilder {
        declarations: Vec::new(),
        declared_set: FxHashSet::default(),
        nodes: Vec::new(),
        node_index: FxHashMap::default(),
        bindings: BTreeMap::new(),
        emits: Vec::new(),
        subjects: Vec::new(),
    }
}

/// Select the per-step scope vector for `worker_rule` against `planned`.
pub(crate) fn worker_rule_scopes<'a>(
    worker_rule: &WorkerRule,
    planned: &'a PlannedRule,
) -> &'a [StepScope] {
    match (worker_rule.slice, &planned.slice) {
        (BindingSlice::FileSlice, RuleSlice::Sliced(slice)) => slice.steps.as_slice(),
        (BindingSlice::Ordinary, RuleSlice::Unsliced | RuleSlice::Sliced(_))
        | (BindingSlice::FileSlice, RuleSlice::Unsliced) => planned.scopes.as_slice(),
    }
}

/// Intern one borrowed merged node into `builder`, upgrading its scope to `PerFile` if any binding needs it.
pub(crate) fn intern_merged_node<'p>(
    builder: &mut LogicalBuilder<'p>,
    call: &'p OperatorCall,
    inputs: Vec<OwnedInput>,
    scope: StepScope,
) -> PlanNodeId {
    let key = MergedNodeKey {
        call: canonicalize_call_for_key(call),
        inputs,
    };
    if let Some(&existing) = builder.node_index.get(&key) {
        let existing_idx = usize::try_from(u32::from(existing)).unwrap_or(0);
        if scope == StepScope::PerFile
            && let Some(slot) = builder.nodes.get_mut(existing_idx)
        {
            slot.scope = StepScope::PerFile;
        }
        existing
    } else {
        let id = PlanNodeId::from(u32::try_from(builder.nodes.len()).unwrap_or(u32::MAX));
        let stored_inputs = key.inputs.clone();
        let stored_call = canonicalize_stored_call(call)
            .map_or(NodeCall::Borrowed(call), |owned| {
                NodeCall::Owned(Box::new(owned))
            });
        builder.nodes.push(MergedNode {
            call: stored_call,
            inputs: stored_inputs,
            scope,
        });
        let _prev = builder.node_index.insert(key, id);
        id
    }
}

/// Intern one synthesized owned merged node into `builder`, upgrading its scope to `PerFile` if needed.
pub(crate) fn intern_merged_node_owned(
    builder: &mut LogicalBuilder<'_>,
    call: OperatorCall,
    inputs: Vec<OwnedInput>,
    scope: StepScope,
) -> PlanNodeId {
    let key = MergedNodeKey {
        call: canonicalize_call_for_key(&call),
        inputs,
    };
    if let Some(&existing) = builder.node_index.get(&key) {
        let existing_idx = usize::try_from(u32::from(existing)).unwrap_or(0);
        if scope == StepScope::PerFile
            && let Some(slot) = builder.nodes.get_mut(existing_idx)
        {
            slot.scope = StepScope::PerFile;
        }
        existing
    } else {
        let id = PlanNodeId::from(u32::try_from(builder.nodes.len()).unwrap_or(u32::MAX));
        let stored_inputs = key.inputs.clone();
        builder.nodes.push(MergedNode {
            call: NodeCall::Owned(Box::new(call)),
            inputs: stored_inputs,
            scope,
        });
        let _prev = builder.node_index.insert(key, id);
        id
    }
}

/// Record a worker rule's frontier declarations, crossing subjects, emit record, and step bindings.
pub(crate) fn finish_worker_rule(
    builder: &mut LogicalBuilder<'_>,
    dense_ordinal: RuleOrdinal,
    worker_rule: &WorkerRule,
    planned: &PlannedRule,
    local_nodes: Vec<PlanNodeId>,
) {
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

/// Finalize `builder` into [`PreparedLogical`].
pub(crate) fn finish_logical_builder(builder: LogicalBuilder<'_>) -> PreparedLogical<'_> {
    PreparedLogical {
        declarations: builder.declarations,
        nodes: builder.nodes,
        bindings: builder.bindings,
        emits: builder.emits,
        subjects: builder.subjects,
    }
}
