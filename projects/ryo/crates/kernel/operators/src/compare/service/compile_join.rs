//! Connected hash-indexed equi-join order planner for Stage-2 comparison compilation.

use super::super::errors::CompareCompileError;
use super::super::schema::{
    CompiledComparePred, CompiledJoinKeyPair, CompiledJoinStep, JoinStepMode,
};
use super::compile::ClauseHoist;
use super::compile_liveness::pred_bindings;
use super::compile_pred::{EquiMatch, compile_pred, extract_equi_keys_into};
use ryo_language::Flag;
use ryo_plan::compare_plan::types::{CompareClause, ComparePredicate};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Consumption status for each top-level general conjunct during join planning.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ConjunctStatus {
    /// Conjunct has not yet been consumed by a join step or post-step filter.
    Unused,
    /// Conjunct has been fully consumed.
    Consumed,
}

/// Join-schedule status for each binding slot during join planning.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BindingJoinStatus {
    /// Binding has not yet been scheduled into the connected join order.
    Pending,
    /// Binding is already in `joined`.
    Joined,
}

/// Completed join plan returned by `build_join_plan`.
pub(super) struct BuiltJoinPlan {
    /// Local filters attached to `seed_binding`.
    pub(super) seed_local: Vec<CompiledComparePred>,
    /// Ordered connected hash-indexed equi-join steps.
    pub(super) steps: Vec<CompiledJoinStep>,
    /// Remaining unconsumed multi-binding predicates evaluated after all joins.
    pub(super) residuals: Vec<CompiledComparePred>,
}

/// Stateful connected join planner accumulating equi-join steps without repeated allocations.
struct JoinPlanner<'a, 'b, 'c> {
    /// Top-level multi-binding conjuncts to consume into equi-keys, post-step filters, or residuals.
    general_conjuncts: &'a [&'a ComparePredicate],
    /// Total number of outer bindings in the clause.
    binding_count: usize,
    /// Binding slots already connected into the join order.
    joined: BTreeSet<usize>,
    /// Per-binding scheduled status.
    binding_status: Vec<BindingJoinStatus>,
    /// Per-conjunct consumption status.
    status: Vec<ConjunctStatus>,
    /// Reusable scratch buffer for probing candidate connectivity.
    probe_keys_scratch: Vec<CompiledJoinKeyPair>,
    /// Clause hoist table for compiling post-step and residual predicates.
    hoist: &'b mut ClauseHoist<'c>,
    /// Accumulated compiled join steps.
    steps: Vec<CompiledJoinStep>,
}

impl JoinPlanner<'_, '_, '_> {
    /// Test whether `cand` connects to `self.joined` via any unused non-constant equi-key conjunct.
    fn binding_connects_to_joined(&mut self, cand: usize) -> Result<Flag, CompareCompileError> {
        for (idx, conj) in self.general_conjuncts.iter().enumerate() {
            if self.status.get(idx).copied() != Some(ConjunctStatus::Unused) {
                continue;
            }
            self.probe_keys_scratch.clear();
            if self.probe_keys_scratch.capacity() > 64_usize {
                self.probe_keys_scratch.shrink_to(64_usize);
            }
            if extract_equi_keys_into(conj, &self.joined, cand, &mut self.probe_keys_scratch)?
                != EquiMatch::None
            {
                return Ok(Flag::Raised);
            }
        }
        Ok(Flag::Lowered)
    }

    /// Choose the first pending binding connectable to `self.joined` via an unused equi-key.
    fn select_next_join_binding(&mut self) -> Result<usize, CompareCompileError> {
        for cand in 0_usize..self.binding_status.len() {
            if self.binding_status.get(cand).copied() == Some(BindingJoinStatus::Pending)
                && self.binding_connects_to_joined(cand)? == Flag::Raised
            {
                return Ok(cand);
            }
        }
        Err(CompareCompileError::UnboundedJoin)
    }

    /// Populate `self.steps[step_idx].key_pairs` and mark fully consumed conjuncts.
    fn collect_step_equi_keys(
        &mut self,
        step_idx: usize,
        next_binding: usize,
    ) -> Result<(), CompareCompileError> {
        let Some(step) = self.steps.get_mut(step_idx) else {
            return Err(CompareCompileError::UnboundedJoin);
        };
        for (idx, conj) in self.general_conjuncts.iter().enumerate() {
            if self.status.get(idx).copied() != Some(ConjunctStatus::Unused) {
                continue;
            }
            if extract_equi_keys_into(conj, &self.joined, next_binding, &mut step.key_pairs)?
                == EquiMatch::Full
                && let Some(slot) = self.status.get_mut(idx)
            {
                *slot = ConjunctStatus::Consumed;
            }
        }
        Ok(())
    }

    /// Populate `self.steps[step_idx].post_step_filters` for conjuncts now covered by `self.joined`.
    fn collect_post_step_filters(
        &mut self,
        step_idx: usize,
        refs_scratch: &mut BTreeSet<usize>,
    ) -> Result<(), CompareCompileError> {
        for (idx, conj) in self.general_conjuncts.iter().enumerate() {
            if self.status.get(idx).copied() != Some(ConjunctStatus::Unused) {
                continue;
            }
            refs_scratch.clear();
            pred_bindings(conj, self.binding_count, refs_scratch);
            if refs_scratch.is_subset(&self.joined) {
                let compiled = compile_pred(conj, self.binding_count, self.hoist)?;
                if let Some(step) = self.steps.get_mut(step_idx) {
                    step.post_step_filters.push(compiled);
                }
                if let Some(slot) = self.status.get_mut(idx) {
                    *slot = ConjunctStatus::Consumed;
                }
            }
        }
        Ok(())
    }
}

/// Build the connected hash-indexed equi-join plan starting from `seed_binding`, rejecting any Cartesian disconnect.
pub(super) fn build_join_plan(
    clause: &CompareClause,
    seed_binding: usize,
    general_conjuncts: &[&ComparePredicate],
    mut local_filters: Vec<Vec<CompiledComparePred>>,
    hoist: &mut ClauseHoist<'_>,
) -> Result<BuiltJoinPlan, CompareCompileError> {
    let binding_count = clause.bindings.len();
    let mut joined = BTreeSet::new();
    joined.extend([seed_binding]);
    let mut binding_status = vec![BindingJoinStatus::Pending; binding_count];
    if let Some(slot) = binding_status.get_mut(seed_binding) {
        *slot = BindingJoinStatus::Joined;
    }
    let mut remaining_count = binding_count.saturating_sub(1_usize);
    let mut empty_locals: Vec<Vec<CompiledComparePred>> = vec![Vec::new(); remaining_count];
    let mut key_bufs: Vec<Vec<CompiledJoinKeyPair>> = vec![Vec::new(); remaining_count];
    let mut filter_bufs: Vec<Vec<CompiledComparePred>> = vec![Vec::new(); remaining_count];
    let mut clear_bufs: Vec<Vec<Count>> = vec![Vec::new(); remaining_count];
    let mut refs_scratch = BTreeSet::new();
    let mut planner = JoinPlanner {
        general_conjuncts,
        binding_count,
        joined,
        binding_status,
        status: vec![ConjunctStatus::Unused; general_conjuncts.len()],
        probe_keys_scratch: Vec::with_capacity(4_usize),
        hoist,
        steps: Vec::with_capacity(remaining_count),
    };

    while remaining_count > 0_usize {
        let next_binding = planner.select_next_join_binding()?;
        if let Some(slot) = planner.binding_status.get_mut(next_binding) {
            *slot = BindingJoinStatus::Joined;
        }
        remaining_count -= 1_usize;
        let rel_name = clause
            .bindings
            .get(next_binding)
            .map_or("", |binding| binding.relation.as_ref());
        let right_relation = planner.hoist.intern_relation(rel_name);
        let Some(empty_local) = empty_locals.pop() else {
            return Err(CompareCompileError::UnboundedJoin);
        };
        let right_local = match local_filters.get_mut(next_binding) {
            Some(slot) => std::mem::replace(slot, empty_local),
            None => empty_local,
        };
        let (Some(key_pairs), Some(post_step_filters), Some(clear_after)) =
            (key_bufs.pop(), filter_bufs.pop(), clear_bufs.pop())
        else {
            return Err(CompareCompileError::UnboundedJoin);
        };
        let step_idx = planner.steps.len();
        planner.steps.push(CompiledJoinStep {
            right_binding: Count(next_binding),
            right_relation,
            mode: JoinStepMode::InnerJoin,
            right_local_filters: right_local,
            key_pairs,
            post_step_filters,
            clear_after,
        });
        planner.collect_step_equi_keys(step_idx, next_binding)?;
        planner.joined.extend([next_binding]);
        planner.collect_post_step_filters(step_idx, &mut refs_scratch)?;
    }

    let mut residuals = Vec::with_capacity(general_conjuncts.len());
    for (idx, conj) in general_conjuncts.iter().enumerate() {
        if planner.status.get(idx).copied() == Some(ConjunctStatus::Unused) {
            residuals.push(compile_pred(conj, binding_count, planner.hoist)?);
        }
    }
    let seed_local = match local_filters.get_mut(seed_binding) {
        Some(slot) => std::mem::take(slot),
        None => Vec::new(),
    };
    Ok(BuiltJoinPlan {
        seed_local,
        steps: planner.steps,
        residuals,
    })
}
