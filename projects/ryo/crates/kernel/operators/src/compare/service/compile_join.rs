//! Connected hash-indexed equi-join order planner for Stage-2 comparison compilation.

use super::super::errors::CompareCompileError;
use super::super::schema::{
    CompiledComparePred, CompiledJoinKeyPair, CompiledJoinStep, JoinStepMode,
};
use super::compile::{ClauseHoist, EquiExtract, compile_pred, extract_equi_keys};
use super::compile_liveness::pred_bindings;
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

/// Test whether `cand` connects to `joined` via any unused non-constant equi-key conjunct.
fn binding_connects_to_joined(
    cand: usize,
    general_conjuncts: &[&ComparePredicate],
    status: &[ConjunctStatus],
    joined: &BTreeSet<usize>,
) -> Result<Flag, CompareCompileError> {
    for (idx, conj) in general_conjuncts.iter().enumerate() {
        if status.get(idx).copied() == Some(ConjunctStatus::Unused)
            && !matches!(extract_equi_keys(conj, joined, cand)?, EquiExtract::None)
        {
            return Ok(Flag::Raised);
        }
    }
    Ok(Flag::Lowered)
}

/// Choose the first pending binding connectable to `joined` via an unused non-constant equi-key.
fn select_next_join_binding(
    binding_status: &[BindingJoinStatus],
    general_conjuncts: &[&ComparePredicate],
    status: &[ConjunctStatus],
    joined: &BTreeSet<usize>,
) -> Result<usize, CompareCompileError> {
    for (cand, &bstat) in binding_status.iter().enumerate() {
        if bstat == BindingJoinStatus::Pending
            && binding_connects_to_joined(cand, general_conjuncts, status, joined)? == Flag::Raised
        {
            return Ok(cand);
        }
    }
    Err(CompareCompileError::UnboundedJoin)
}

/// Collect equi-join key pairs connecting `joined` to `next_binding`, marking fully consumed conjuncts.
fn collect_step_equi_keys(
    general_conjuncts: &[&ComparePredicate],
    status: &mut [ConjunctStatus],
    joined: &BTreeSet<usize>,
    next_binding: usize,
) -> Result<Vec<CompiledJoinKeyPair>, CompareCompileError> {
    let mut key_pairs = Vec::new();
    for (idx, conj) in general_conjuncts.iter().enumerate() {
        if status.get(idx).copied() != Some(ConjunctStatus::Unused) {
            continue;
        }
        match extract_equi_keys(conj, joined, next_binding)? {
            EquiExtract::Full(pairs) => {
                key_pairs.extend(pairs);
                if let Some(slot) = status.get_mut(idx) {
                    *slot = ConjunctStatus::Consumed;
                }
            }
            EquiExtract::Partial(pairs) => {
                key_pairs.extend(pairs);
            }
            EquiExtract::None => {}
        }
    }
    Ok(key_pairs)
}

/// Collect unused conjuncts whose referenced bindings are now all present in `joined`.
fn collect_post_step_filters(
    general_conjuncts: &[&ComparePredicate],
    status: &mut [ConjunctStatus],
    joined: &BTreeSet<usize>,
    binding_count: usize,
    hoist: &mut ClauseHoist<'_>,
    refs_scratch: &mut BTreeSet<usize>,
) -> Result<Vec<CompiledComparePred>, CompareCompileError> {
    let mut post_step_filters = Vec::new();
    for (idx, conj) in general_conjuncts.iter().enumerate() {
        if status.get(idx).copied() != Some(ConjunctStatus::Unused) {
            continue;
        }
        refs_scratch.clear();
        pred_bindings(conj, binding_count, refs_scratch);
        if refs_scratch.is_subset(joined) {
            post_step_filters.push(compile_pred(conj, binding_count, hoist)?);
            if let Some(slot) = status.get_mut(idx) {
                *slot = ConjunctStatus::Consumed;
            }
        }
    }
    Ok(post_step_filters)
}

/// Build the connected hash-indexed equi-join plan starting from `seed_binding`, rejecting any Cartesian disconnect.
pub(super) fn build_join_plan(
    clause: &CompareClause,
    seed_binding: usize,
    general_conjuncts: &[&ComparePredicate],
    local_filters: &mut [Vec<CompiledComparePred>],
    hoist: &mut ClauseHoist<'_>,
) -> Result<(Vec<CompiledJoinStep>, Vec<CompiledComparePred>), CompareCompileError> {
    let binding_count = clause.bindings.len();
    let mut joined = BTreeSet::new();
    joined.extend([seed_binding]);
    let mut binding_status = vec![BindingJoinStatus::Pending; binding_count];
    if let Some(slot) = binding_status.get_mut(seed_binding) {
        *slot = BindingJoinStatus::Joined;
    }
    let mut remaining_count = binding_count.saturating_sub(1_usize);
    let mut status = vec![ConjunctStatus::Unused; general_conjuncts.len()];
    let mut steps = Vec::with_capacity(remaining_count);
    let mut refs_scratch = BTreeSet::new();

    while remaining_count > 0_usize {
        let next_binding =
            select_next_join_binding(&binding_status, general_conjuncts, &status, &joined)?;
        if let Some(slot) = binding_status.get_mut(next_binding) {
            *slot = BindingJoinStatus::Joined;
        }
        remaining_count -= 1_usize;
        let key_pairs =
            collect_step_equi_keys(general_conjuncts, &mut status, &joined, next_binding)?;
        joined.extend([next_binding]);
        let post_step_filters = collect_post_step_filters(
            general_conjuncts,
            &mut status,
            &joined,
            binding_count,
            hoist,
            &mut refs_scratch,
        )?;
        let rel_name = clause
            .bindings
            .get(next_binding)
            .map_or("", |binding| binding.relation.as_ref());
        let right_relation = hoist.intern_relation(rel_name);
        let right_local = local_filters
            .get_mut(next_binding)
            .map(std::mem::take)
            .unwrap_or_default();
        steps.push(CompiledJoinStep {
            right_binding: Count(next_binding),
            right_relation,
            mode: JoinStepMode::InnerJoin,
            right_local_filters: right_local,
            key_pairs,
            post_step_filters,
            clear_after: Box::new([]),
        });
    }

    let mut residuals = Vec::new();
    for (idx, conj) in general_conjuncts.iter().enumerate() {
        if status.get(idx).copied() == Some(ConjunctStatus::Unused) {
            residuals.push(compile_pred(conj, binding_count, hoist)?);
        }
    }
    Ok((steps, residuals))
}
