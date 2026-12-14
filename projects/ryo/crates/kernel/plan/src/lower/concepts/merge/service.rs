//! Merge worker rules into one logical graph, interning nodes and recording emits.

use crate::expansion::concepts::state::service::remap_call;
use crate::expansion::types::Steps;
use crate::lower::concepts::bases::service::BaseInputs;
use crate::lower::concepts::bases::types::{
    LogicalEmitRecord, LogicalSubjectRecord, MergedNode, NodeCall, OwnedDeclaration, OwnedInput,
    ResolvedWorkerBase,
};
use crate::lower::concepts::canonical::interface::{
    CanonicalServicePort, MergeKeyServicePort, ProjectionColumnsServicePort,
    ScanConditionServicePort,
};
use crate::lower::concepts::cse::service::{ScanWidening, build_wrapper_projection};
use crate::lower::concepts::cse::types::{
    RuleIndex, RuleStepKey, WidenPlan, WidenReuse, WidenedRuleMeta,
};
use crate::lower::concepts::intern::service::StepInterner;
use crate::lower::concepts::intern::types::SharedPlanData;
use crate::lower::concepts::merge::types::{LogicalBuilder, MergedNodeKey, PreparedLogical};
use crate::lower::concepts::unfold::service::BaseProjections;
use crate::lower::types::{BindingSlice, Plan, PlannedRule, RuleEmit, WorkerRule};
use crate::partition::types::{RuleCut, RuleSlice};
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::compare::service::expression;
use ryo_operators::{
    InputNumber, OperatorCall, OperatorCatalog, PlanNodeId, RowCondition, RuleOrdinal, StepNumber,
    StepScope,
};
use ryo_relations::catalog::interface::Catalog;
use ryo_table::NameText;
use ryo_tree::Presence;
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

/// Inputs shared across every normalization and merge session of a planner.
#[derive(Debug)]
pub(crate) struct MergeSessions<C, O, I> {
    /// Catalog inputs used to resolve worker bindings.
    bases: BaseInputs<C, I>,
    /// Operator inputs used to build the logical graph.
    operators: O,
    /// Lowering recorder borrowed by each session.
    instruments: I,
}

impl<C: Catalog, O: OperatorCatalog, I: Instruments> MergeSessions<C, O, I> {
    /// Bind the planner's long-lived inputs once.
    pub(crate) fn new(catalog: C, operators: O, instruments: I) -> Self {
        Self {
            bases: BaseInputs::new(catalog, instruments.clone()),
            operators,
            instruments,
        }
    }
}

impl<C, O, I> AsRef<I> for MergeSessions<C, O, I> {
    fn as_ref(&self) -> &I {
        &self.instruments
    }
}

/// Merge all worker bindings against a single catalog and operator set.
#[derive(Debug)]
pub(crate) struct LogicalMerge<'i, C, O, I, N> {
    /// Unfold one-to-one projections before interning each batch of steps.
    projections: BaseProjections<'i, I, N>,
    /// Intern literals and normalize select aliases for a batch of steps.
    interner: StepInterner<'i, I, N>,
    /// Shared source of native base information during lowering and merging.
    bases: &'i BaseInputs<C, I>,
    /// Determine the inputs of each operator call.
    operators: &'i O,
    /// Find compatible scans before assigning node ids.
    widening: ScanWidening<'i, I, N>,
    /// Derive normalized merge keys and executable predicates.
    normalization: N,
    /// Shared with the lowering service.
    instruments: &'i I,
}

impl<'i, C: Catalog, O: OperatorCatalog, I: Instruments, N> LogicalMerge<'i, C, O, I, N>
where
    N: CanonicalServicePort
        + MergeKeyServicePort
        + ProjectionColumnsServicePort
        + ScanConditionServicePort,
{
    /// Use the same normalization rules throughout a merge.
    pub(crate) fn new(sessions: &'i MergeSessions<C, O, I>, normalization: N) -> Self
    where
        N: Clone,
    {
        let MergeSessions {
            bases,
            operators,
            instruments,
        } = sessions;
        Self {
            widening: ScanWidening::new(instruments, normalization.clone()),
            projections: BaseProjections::new(instruments, normalization.clone()),
            interner: StepInterner::new(instruments, normalization.clone()),
            bases,
            operators,
            normalization,
            instruments,
        }
    }

    /// Intern one borrowed merged node into `builder`, upgrading its scope to `PerFile` if any binding needs it.
    pub(crate) fn intern_merged_node<'p>(
        &self,
        builder: &mut LogicalBuilder<'p>,
        call: &'p OperatorCall,
        inputs: Vec<OwnedInput>,
        scope: StepScope,
    ) -> PlanNodeId {
        let key = MergedNodeKey {
            call: self.canonicalize_call_for_key(call),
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
            let stored_call = self
                .canonicalize_stored_call(call)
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
    fn intern_merged_node_owned(
        &self,
        builder: &mut LogicalBuilder<'_>,
        call: OperatorCall,
        inputs: Vec<OwnedInput>,
        scope: StepScope,
    ) -> PlanNodeId {
        let key = MergedNodeKey {
            call: self.canonicalize_call_for_key(&call),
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

    /// Normalize the marked pack and retain its keys for any later rule rewrites.
    pub(crate) fn normalize_pack(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        shared: &mut SharedPlanData,
    ) -> Vec<Option<NameText<'static>>> {
        let keys = self.bases.collect_unique_keys(&plan.relations);
        self.normalize_steps(steps, plan, &keys, shared);
        keys
    }

    /// Normalize both newly marked packs and rewritten rule steps before partitioning.
    pub(crate) fn normalize_steps(
        &self,
        steps: &mut Steps,
        plan: &Plan,
        keys: &[Option<NameText<'static>>],
        shared: &mut SharedPlanData,
    ) {
        self.projections
            .unfold_base_projections(steps, &plan.relations, keys);
        let inner = steps.as_mut();
        self.interner
            .intern_steps(shared, &mut inner.calls, &inner.shapes);
    }

    /// Collect per-rule consumer lists and resolved base inputs for cross-rule projection widening.
    fn collect_widened_rule_metas(
        &self,
        plan: &Plan,
        rules: &[WorkerRule],
    ) -> Vec<WidenedRuleMeta> {
        let mut rule_metas = Vec::with_capacity(rules.len());
        for worker_rule in rules {
            let Some(&plan_idx) = plan.indices.get(&worker_rule.rule) else {
                rule_metas.push(WidenedRuleMeta::default());
                continue;
            };
            let Some(planned) = plan.rules.get(usize::from(plan_idx)) else {
                rule_metas.push(WidenedRuleMeta::default());
                continue;
            };
            let mut consumers: Vec<Vec<StepNumber>> = vec![Vec::new(); planned.steps.len()];
            let mut bases: FxHashMap<StepNumber, ResolvedWorkerBase> = FxHashMap::default();
            for (step_pos, step_call) in planned.steps.iter().enumerate() {
                let step_num = StepNumber::from(step_pos);
                if let OperatorCall::Base(rel_input) = step_call {
                    let resolved = self
                        .bases
                        .resolve_worker_base(plan, worker_rule, *rel_input);
                    let _prev = bases.insert(step_num, resolved);
                    continue;
                }
                for src_step in self.operators.inputs(step_call).0 {
                    if let Some(list) = consumers.get_mut(usize::from(src_step)) {
                        list.push(step_num);
                    }
                }
            }
            rule_metas.push(WidenedRuleMeta { consumers, bases });
        }
        rule_metas
    }

    /// Reports whether `rules` contain at least two `Select` steps eligible for cross-rule widening.
    fn has_multiple_selects(plan: &Plan, rules: &[WorkerRule]) -> Presence {
        let mut select_steps: usize = 0;
        for worker_rule in rules {
            let Some(&plan_idx) = plan.indices.get(&worker_rule.rule) else {
                continue;
            };
            let Some(planned) = plan.rules.get(usize::from(plan_idx)) else {
                continue;
            };
            for step_call in &planned.steps {
                if matches!(step_call, OperatorCall::Select(_)) {
                    select_steps += 1;
                    if select_steps >= 2 {
                        return Presence::Present;
                    }
                }
            }
        }
        Presence::Absent
    }

    /// Build the merged logical graph for `rules` over `plan`.
    pub(crate) fn build_logical_plan<'p>(
        &self,
        plan: &'p Plan,
        rules: &[WorkerRule],
    ) -> PreparedLogical<'p> {
        let point = concat!(module_path!(), stringify!(::build_logical_plan)).into();
        self.instruments.measure(point, || {
            let (mut rule_metas, widen_plan) =
                if Self::has_multiple_selects(plan, rules) == Presence::Present {
                    let metas = self.collect_widened_rule_metas(plan, rules);
                    let widen = self.widening.build_widen_plan(plan, rules, &metas);
                    (metas, widen)
                } else {
                    (Vec::new(), WidenPlan::default())
                };
            let mut builder = new_logical_builder();
            for (dense_idx, worker_rule) in rules.iter().enumerate() {
                let resolved_bases = rule_metas.get_mut(dense_idx).map(|meta| &mut meta.bases);
                self.merge_worker_rule(
                    &mut builder,
                    plan,
                    &widen_plan,
                    resolved_bases,
                    RuleIndex(dense_idx),
                    worker_rule,
                );
            }
            finish_logical_builder(builder)
        })
    }

    /// Merge one [`WorkerRule`] into `builder`.
    fn merge_worker_rule<'p>(
        &self,
        builder: &mut LogicalBuilder<'p>,
        plan: &'p Plan,
        widen_plan: &WidenPlan,
        mut resolved_bases: Option<&mut FxHashMap<StepNumber, ResolvedWorkerBase>>,
        rule_index: RuleIndex,
        worker_rule: &WorkerRule,
    ) {
        let dense_ordinal = RuleOrdinal::from(u32::try_from(rule_index.0).unwrap_or(u32::MAX));
        let Some(&plan_idx) = plan.indices.get(&worker_rule.rule) else {
            return;
        };
        let Some(planned) = plan.rules.get(usize::from(plan_idx)) else {
            return;
        };
        let step_scopes = worker_rule_scopes(worker_rule, planned);
        let mut local_nodes: Vec<PlanNodeId> = Vec::with_capacity(planned.steps.len());

        for (step_idx, call) in planned.steps.iter().enumerate() {
            let scope = step_scopes
                .get(step_idx)
                .copied()
                .unwrap_or(StepScope::CrossFile);
            let step_key = RuleStepKey {
                rule: rule_index,
                step: StepNumber::from(step_idx),
            };
            if let Some(action) = widen_plan.actions.get(&step_key)
                && let Some(&base_node) = local_nodes.get(usize::from(action.base_step))
                && let Some(group) = widen_plan.groups.get(action.group_index.0)
            {
                let widened_id = self.intern_merged_node_owned(
                    builder,
                    group.widened_call.clone(),
                    vec![OwnedInput::Node(base_node)],
                    scope,
                );
                let step_node = match action.reuse {
                    WidenReuse::Direct => widened_id,
                    WidenReuse::Project => {
                        if let OperatorCall::Select(orig_select) = call
                            && let Some(wrapper) = build_wrapper_projection(orig_select)
                        {
                            self.intern_merged_node_owned(
                                builder,
                                wrapper,
                                vec![OwnedInput::Node(widened_id)],
                                scope,
                            )
                        } else {
                            widened_id
                        }
                    }
                };
                local_nodes.push(step_node);
                continue;
            }
            let inputs = if let OperatorCall::Base(rel_input) = call {
                let resolved = resolved_bases
                    .as_deref_mut()
                    .and_then(|bases| bases.remove(&StepNumber::from(step_idx)))
                    .unwrap_or_else(|| {
                        self.bases
                            .resolve_worker_base(plan, worker_rule, *rel_input)
                    });
                if builder.declared_set.insert(resolved.owned.clone()) {
                    builder.declarations.push(OwnedDeclaration {
                        input: resolved.owned.clone(),
                        shape: resolved.shape,
                    });
                }
                vec![resolved.owned]
            } else {
                self.operators
                    .inputs(call)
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
            local_nodes.push(self.intern_merged_node(builder, call, inputs, scope));
        }

        finish_worker_rule(builder, dense_ordinal, worker_rule, planned, local_nodes);
    }

    /// Build an alpha-normalized, predicate-canonicalized [`OperatorCall`] for [`MergedNodeKey`].
    pub(crate) fn canonicalize_call_for_key(&self, call: &OperatorCall) -> OperatorCall {
        let mut remapped = remap_call(call, |_| StepNumber::from(0_usize));
        let OperatorCall::Select(select) = &mut remapped else {
            return remapped;
        };
        self.normalization.normalize_key(select);
        remapped
    }

    /// If `call` is a `Select` whose condition simplifies under predicate canonicalization, return an
    /// owned copy preserving the rule's real source aliases so downstream execution benefits too.
    fn canonicalize_stored_call(&self, call: &OperatorCall) -> Option<OperatorCall> {
        let OperatorCall::Select(select) = call else {
            return None;
        };
        if self.normalization.has_canonical_aliases(select) == Presence::Present {
            return None;
        }
        let RowCondition::Tested(cond) = &select.condition else {
            return None;
        };
        let orig = expression(cond);
        let canon = self.normalization.canonicalize_expr(orig);
        if canon == *orig {
            return None;
        }
        let mut updated = select.clone();
        updated.condition = RowCondition::Tested(canon.into());
        Some(OperatorCall::Select(updated))
    }
}
