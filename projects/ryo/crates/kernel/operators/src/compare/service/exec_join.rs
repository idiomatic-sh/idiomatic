//! Hash-indexed equi-join and deduplicated semi-join step executor for Stage-2 comparison clauses.

use super::super::errors::CompareExecError;
use super::super::schema::{CompareRow, CompiledJoinStep, JoinStepMode, RelationTable};
use super::eval::{BoundRow, JoinKey, KeyOutcome, KeySide, eval_join_key};
use super::exec_index::{ClauseIndexes, JoinBudget, all_preds_hold};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::Flag;
use ryo_table::table::types::Count;

/// High-water capacity cap for reusable probe-slot scratch buffers.
const PROBE_SLOTS_RETAIN_CAP: usize = 256_usize;

/// Clear bindings in `clear_after` and deduplicate surviving tuples in place.
fn clear_and_dedup_tuples<'a>(
    clear_after: &[Count],
    mut tuples: Vec<Vec<BoundRow<'a>>>,
) -> Vec<Vec<BoundRow<'a>>> {
    if clear_after.is_empty() || tuples.len() <= 1_usize {
        return tuples;
    }
    let mut seen: FxHashSet<Box<[BoundRow<'a>]>> = FxHashSet::default();
    tuples.retain_mut(|tuple| {
        for &dead in clear_after {
            if let Some(slot) = tuple.get_mut(usize::from(dead)) {
                *slot = BoundRow::Empty;
            }
        }
        let key: Box<[BoundRow<'a>]> = tuple.as_slice().into();
        seen.insert(key)
    });
    tuples
}

/// Stateful runner for one Stage-2 join step.
struct JoinStepRunner<'a, 'b> {
    /// Immutable view over validated tables and prebuilt clause indexes.
    indexes: &'b ClauseIndexes<'a, 'b>,
    /// Clause-wide probe and fanout budget.
    budget: &'b mut JoinBudget,
}

impl<'a> JoinStepRunner<'a, '_> {
    /// Execute a pure key-only semi-join step in place using a deduplicated `FxHashSet<JoinKey>`.
    fn execute_key_only_semi_join(
        &mut self,
        step: &CompiledJoinStep,
        right_table: &'a RelationTable,
        mut current: Vec<Vec<BoundRow<'a>>>,
    ) -> Result<Vec<Vec<BoundRow<'a>>>, CompareExecError> {
        let right_idx = usize::from(step.right_binding);
        let mut build_slots = vec![BoundRow::Empty; right_idx + 1_usize];
        let mut keys: FxHashSet<JoinKey> = FxHashSet::default();
        for row in &right_table.rows {
            if let Some(slot) = build_slots.get_mut(right_idx) {
                *slot = BoundRow::Row(row);
            }
            if all_preds_hold(
                &step.right_local_filters,
                &build_slots,
                self.indexes,
                self.budget,
            )? == Flag::Lowered
            {
                continue;
            }
            if let KeyOutcome::Ready(key) =
                eval_join_key(&step.key_pairs, KeySide::Build, &build_slots)?
            {
                keys.extend([key]);
            }
        }
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let mut write = 0_usize;
        for read in 0_usize..current.len() {
            self.budget.record_key_probe();
            let keep = if let Some(tuple) = current.get(read) {
                match eval_join_key(&step.key_pairs, KeySide::Probe, tuple)? {
                    KeyOutcome::Ready(probe_key) => keys.contains(&probe_key),
                    KeyOutcome::Absent => false,
                }
            } else {
                false
            };
            if keep {
                if write != read {
                    current.swap(write, read);
                }
                write += 1_usize;
            }
        }
        current.truncate(write);
        Ok(clear_and_dedup_tuples(&step.clear_after, current))
    }

    /// Build a deduplicated hash-bucket table over `right_table` in a single hash lookup per row.
    fn build_join_hash_index(
        &mut self,
        step: &CompiledJoinStep,
        right_table: &'a RelationTable,
    ) -> Result<FxHashMap<JoinKey, Vec<&'a CompareRow>>, CompareExecError> {
        let right_idx = usize::from(step.right_binding);
        let mut build_slots = vec![BoundRow::Empty; right_idx + 1_usize];
        let mut raw_index: FxHashMap<JoinKey, (Vec<&'a CompareRow>, FxHashSet<&'a CompareRow>)> =
            FxHashMap::default();
        for row in &right_table.rows {
            if let Some(slot) = build_slots.get_mut(right_idx) {
                *slot = BoundRow::Row(row);
            }
            if all_preds_hold(
                &step.right_local_filters,
                &build_slots,
                self.indexes,
                self.budget,
            )? == Flag::Lowered
            {
                continue;
            }
            if let KeyOutcome::Ready(key) =
                eval_join_key(&step.key_pairs, KeySide::Build, &build_slots)?
            {
                let (rows_vec, dedup_set) = raw_index.entry(key).or_default();
                if dedup_set.insert(row) {
                    rows_vec.push(row);
                }
            }
        }
        Ok(raw_index
            .into_iter()
            .map(|(key, (rows_vec, _))| (key, rows_vec))
            .collect())
    }
}

/// Mutable scratch buffers and budget counters threaded across join-bucket probes.
struct JoinProbeState<'a, 'b> {
    /// Immutable view over prebuilt clause indexes.
    indexes: &'b ClauseIndexes<'a, 'b>,
    /// Query-level probe and fanout budget.
    budget: &'b mut JoinBudget,
    /// Reusable probe-row buffer mutated in place for each candidate match.
    probe_slots: Vec<BoundRow<'a>>,
    /// Accumulated per-key fanout probe counts for multi-row buckets.
    per_key_probes: FxHashMap<JoinKey, usize>,
    /// Output surviving tuples for the current join step.
    next_rows: Vec<Vec<BoundRow<'a>>>,
}

impl<'a> JoinProbeState<'a, '_> {
    /// Probe one matched hash bucket `matches` against `tuple`, appending surviving tuples.
    fn probe_bucket(
        &mut self,
        step: &CompiledJoinStep,
        right_idx: usize,
        tuple: Vec<BoundRow<'a>>,
        probe_key: JoinKey,
        matches: &[&'a CompareRow],
    ) -> Result<(), CompareExecError> {
        let multi_row_bucket = matches.len() > 1_usize;
        let mut probed_in_bucket = 0_usize;
        self.probe_slots.clear();
        if self.probe_slots.capacity() > PROBE_SLOTS_RETAIN_CAP {
            self.probe_slots.shrink_to(PROBE_SLOTS_RETAIN_CAP);
        }
        self.probe_slots.extend_from_slice(&tuple);
        for &matched_row in matches {
            if multi_row_bucket {
                self.budget.record_probe()?;
                probed_in_bucket = probed_in_bucket.saturating_add(1_usize);
                let prev_total = match self.per_key_probes.get(&probe_key) {
                    Some(&count) => count,
                    None => 0_usize,
                };
                self.budget
                    .check_key_fanout(prev_total.saturating_add(probed_in_bucket))?;
            } else {
                self.budget.record_key_probe();
            }
            if let Some(slot) = self.probe_slots.get_mut(right_idx) {
                *slot = BoundRow::Row(matched_row);
            }
            if all_preds_hold(
                &step.post_step_filters,
                &self.probe_slots,
                self.indexes,
                self.budget,
            )? == Flag::Raised
            {
                if step.mode == JoinStepMode::SemiJoin {
                    self.next_rows.push(tuple);
                    break;
                }
                self.next_rows.push(Vec::from(self.probe_slots.as_slice()));
                if multi_row_bucket {
                    self.budget.check_intermediate_rows(self.next_rows.len())?;
                }
            }
        }
        if multi_row_bucket && probed_in_bucket > 0_usize {
            let entry = self.per_key_probes.entry(probe_key).or_insert(0_usize);
            *entry = entry.saturating_add(probed_in_bucket);
            self.budget.check_key_fanout(*entry)?;
        }
        Ok(())
    }
}

/// Execute one hash-indexed equi-join or deduplicated semi-join step over surviving row tuples.
pub(super) fn execute_join_step<'a>(
    step: &CompiledJoinStep,
    current: Vec<Vec<BoundRow<'a>>>,
    indexes: &ClauseIndexes<'a, '_>,
    budget: &mut JoinBudget,
) -> Result<Vec<Vec<BoundRow<'a>>>, CompareExecError> {
    if current.is_empty() {
        return Ok(Vec::new());
    }
    let right_table = indexes.ctx.table(step.right_relation)?;
    if right_table.rows.is_empty() {
        return Ok(Vec::new());
    }
    let hash_index = {
        let mut runner = JoinStepRunner { indexes, budget };
        if step.mode == JoinStepMode::SemiJoin && step.post_step_filters.is_empty() {
            return runner.execute_key_only_semi_join(step, right_table, current);
        }
        runner.build_join_hash_index(step, right_table)?
    };
    if hash_index.is_empty() {
        return Ok(Vec::new());
    }
    let right_idx = usize::from(step.right_binding);
    let mut state = JoinProbeState {
        indexes,
        budget,
        probe_slots: Vec::with_capacity(right_idx + 1_usize),
        per_key_probes: FxHashMap::default(),
        next_rows: Vec::with_capacity(current.len()),
    };
    for tuple in current {
        let KeyOutcome::Ready(probe_key) = eval_join_key(&step.key_pairs, KeySide::Probe, &tuple)?
        else {
            continue;
        };
        let Some(matches) = hash_index.get(&probe_key) else {
            continue;
        };
        state.probe_bucket(step, right_idx, tuple, probe_key, matches)?;
    }
    Ok(clear_and_dedup_tuples(&step.clear_after, state.next_rows))
}
