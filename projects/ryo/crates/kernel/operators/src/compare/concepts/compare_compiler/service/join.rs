//! Connected hash-indexed equi-join order planner for Stage-2 comparison compilation.

use super::super::super::super::errors::PlanCompileError;
use super::super::super::ir::schema::{
    BindingIndex, CompareBindingCount, CompiledComparePred, CompiledJoinKeyPair, CompiledJoinStep,
    JoinStepMode, RelationLookup, StepIndex,
};
use super::super::types::{
    BindingJoinStatus, BuiltJoinPlan, ClauseHoist, ConjunctStatus, EquiMatch, JoinPlanInput,
    JoinPlanState,
};
use super::{CompareCompilerService, expr, liveness};
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_plan::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use ryo_relations::table::types::Count;
use std::collections::BTreeSet;

impl<L: CompareLowererServicePort, I: Instruments> CompareCompilerService<L, I> {
    /// Select the next pending binding connectable to `state.joined` via an unused equi-join key.
    fn select_next_binding(
        &self,
        state: &mut JoinPlanState<'_, '_, '_>,
    ) -> Result<BindingIndex, PlanCompileError> {
        for cand in 0_usize..state.binding_status.len() {
            if state.binding_status.get(cand).copied() != Some(BindingJoinStatus::Pending) {
                continue;
            }
            let cand_idx = BindingIndex(cand);
            if self.binding_connects(
                cand_idx,
                state.general_conjuncts,
                state.status.as_slice(),
                &state.joined,
                &mut state.probe_keys_scratch,
            )? == Flag::Raised
            {
                return Ok(cand_idx);
            }
        }
        Err(PlanCompileError::UnboundedJoin)
    }

    /// Populate equi-join key pairs and post-step filters for `step_idx` joining `next_binding`.
    fn populate_join_step(
        &self,
        state: &mut JoinPlanState<'_, '_, '_>,
        step_idx: StepIndex,
        next_binding: BindingIndex,
    ) -> Result<(), PlanCompileError> {
        {
            let Some(step) = state.steps.get_mut(step_idx.0) else {
                return Err(PlanCompileError::UnboundedJoin);
            };
            for (idx, conj) in state.general_conjuncts.iter().enumerate() {
                if state.status.get(idx).copied() != Some(ConjunctStatus::Unused) {
                    continue;
                }
                if self.extract_equi_keys(conj, &state.joined, next_binding, &mut step.key_pairs)?
                    == EquiMatch::Full
                    && let Some(slot) = state.status.get_mut(idx)
                {
                    *slot = ConjunctStatus::Consumed;
                }
            }
        }
        state.joined.extend([next_binding]);
        for (idx, conj) in state.general_conjuncts.iter().enumerate() {
            if state.status.get(idx).copied() != Some(ConjunctStatus::Unused) {
                continue;
            }
            state.refs_scratch.clear();
            liveness::collect_pred_bindings(conj, state.binding_count, &mut state.refs_scratch);
            if state.refs_scratch.is_subset(&state.joined) {
                let compiled = self.compile_pred(conj, state.binding_count, state.hoist)?;
                if let Some(step) = state.steps.get_mut(step_idx.0) {
                    step.post_step_filters.push(compiled);
                }
                if let Some(slot) = state.status.get_mut(idx) {
                    *slot = ConjunctStatus::Consumed;
                }
            }
        }
        Ok(())
    }

    /// Plan a connected hash-indexed equi-join order over all bindings of a comparison clause.
    pub(super) fn build_join_plan(
        &self,
        mut input: JoinPlanInput<'_>,
        hoist: &mut ClauseHoist<'_>,
    ) -> Result<BuiltJoinPlan, PlanCompileError> {
        let binding_count = CompareBindingCount(input.clause.bindings.len());
        let mut joined = BTreeSet::new();
        joined.extend([input.seed_binding]);
        let mut binding_status = vec![BindingJoinStatus::Pending; binding_count.0];
        if let Some(slot) = binding_status.get_mut(input.seed_binding.0) {
            *slot = BindingJoinStatus::Joined;
        }
        let mut remaining_count = binding_count.0.saturating_sub(1_usize);
        let mut empty_locals: Vec<Vec<CompiledComparePred>> = vec![Vec::new(); remaining_count];
        let mut key_bufs: Vec<Vec<CompiledJoinKeyPair>> = vec![Vec::new(); remaining_count];
        let mut filter_bufs: Vec<Vec<CompiledComparePred>> = vec![Vec::new(); remaining_count];
        let mut clear_bufs: Vec<Vec<Count>> = vec![Vec::new(); remaining_count];
        let mut state = JoinPlanState {
            general_conjuncts: input.general_conjuncts,
            binding_count,
            joined,
            binding_status,
            status: vec![ConjunctStatus::Unused; input.general_conjuncts.len()],
            probe_keys_scratch: Vec::with_capacity(4_usize),
            refs_scratch: BTreeSet::new(),
            hoist,
            steps: Vec::with_capacity(remaining_count),
        };

        while remaining_count > 0_usize {
            let next_binding = self.select_next_binding(&mut state)?;
            if let Some(slot) = state.binding_status.get_mut(next_binding.0) {
                *slot = BindingJoinStatus::Joined;
            }
            remaining_count -= 1_usize;
            let Some(binding_plan) = input.clause.bindings.get(next_binding.0) else {
                return Err(PlanCompileError::UnboundedJoin);
            };
            let right_relation = expr::intern_relation(
                state.hoist.relations,
                RelationLookup(binding_plan.relation.as_ref()),
            );
            let Some(empty_local) = empty_locals.pop() else {
                return Err(PlanCompileError::UnboundedJoin);
            };
            let right_local = match input.local_filters.get_mut(next_binding.0) {
                Some(slot) => std::mem::replace(slot, empty_local),
                None => empty_local,
            };
            let (Some(key_pairs), Some(post_step_filters), Some(clear_after)) =
                (key_bufs.pop(), filter_bufs.pop(), clear_bufs.pop())
            else {
                return Err(PlanCompileError::UnboundedJoin);
            };
            let step_idx = StepIndex(state.steps.len());
            state.steps.push(CompiledJoinStep {
                right_binding: Count(next_binding.0),
                right_relation,
                mode: JoinStepMode::InnerJoin,
                right_local_filters: right_local,
                key_pairs,
                post_step_filters,
                clear_after,
            });
            self.populate_join_step(&mut state, step_idx, next_binding)?;
        }

        let mut residuals = Vec::with_capacity(input.general_conjuncts.len());
        for (idx, conj) in input.general_conjuncts.iter().enumerate() {
            if state.status.get(idx).copied() == Some(ConjunctStatus::Unused) {
                residuals.push(self.compile_pred(conj, binding_count, state.hoist)?);
            }
        }
        let seed_local = match input.local_filters.get_mut(input.seed_binding.0) {
            Some(slot) => std::mem::take(slot),
            None => Vec::new(),
        };
        Ok(BuiltJoinPlan {
            seed_local,
            steps: state.steps,
            residuals,
        })
    }
}
