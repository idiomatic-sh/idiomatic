//! Hash-indexed equi-join and deduplicated semi-join step execution.

use super::super::super::super::errors::CompareExecError;
use super::super::super::super::schema::{CompareRow, RelationSet};
use super::super::super::ir::schema::{
    BindingIndex, BucketId, CompiledJoinStep, JoinStepMode, ProbeCount,
};
use super::super::constants::PROBE_SLOTS_RETAIN_CAP;
use super::super::types::{
    BoundRow, BoundTupleKey, ClauseIndexes, JoinBucketRowKey, JoinBudget, JoinHashBuckets, JoinKey,
    JoinProbeBuffers, KeyOutcome, KeySide, MatchedJoinRow,
};
use super::{ctx, eval, pred};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::Flag;
use ryo_relations::table::types::Count;

/// Clear dead bindings listed in `clear_after` and deduplicate surviving tuples in place.
fn clear_and_dedup_tuples<'a>(
    clear_after: &[Count],
    mut tuples: Vec<Vec<BoundRow<'a>>>,
) -> Vec<Vec<BoundRow<'a>>> {
    if clear_after.is_empty() || tuples.len() <= 1_usize {
        return tuples;
    }
    let mut seen: FxHashSet<BoundTupleKey<'a>> = FxHashSet::with_hasher(FxBuildHasher);
    tuples.retain_mut(|tuple| {
        for &dead in clear_after {
            if let Some(slot) = tuple.get_mut(usize::from(dead)) {
                *slot = BoundRow::Empty;
            }
        }
        let key = BoundTupleKey(tuple.as_slice().into());
        seen.insert(key)
    });
    tuples
}

impl JoinBudget {
    /// Execute a filter-free semi-join step in place against a deduplicated `FxHashSet<JoinKey>`.
    fn run_key_only_semi_join<'a, 'p>(
        &mut self,
        step: &'p CompiledJoinStep,
        right_table: &'a RelationSet,
        mut current: Vec<Vec<BoundRow<'a>>>,
        indexes: &'p ClauseIndexes<'a, 'p>,
    ) -> Result<Vec<Vec<BoundRow<'a>>>, CompareExecError> {
        let right_idx = usize::from(step.right_binding);
        let mut build_slots = vec![BoundRow::Empty; right_idx + 1_usize];
        let mut keys: FxHashSet<JoinKey> = FxHashSet::with_hasher(FxBuildHasher);
        for row in &right_table.rows {
            if let Some(slot) = build_slots.get_mut(right_idx) {
                *slot = BoundRow::Row(row);
            }
            if pred::eval_all_preds(
                step.right_local_filters.as_slice(),
                build_slots.as_slice(),
                indexes,
                self,
            )? == Flag::Lowered
            {
                continue;
            }
            if let KeyOutcome::Ready(key) =
                eval::eval_join_key(step.key_pairs.as_slice(), KeySide::Build, &build_slots)?
            {
                keys.extend([key]);
            }
        }
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let mut write = 0_usize;
        for read in 0_usize..current.len() {
            self.key_probes = ProbeCount(self.key_probes.0.saturating_add(1_usize));
            let keep = if let Some(tuple) = current.get(read) {
                match eval::eval_join_key(step.key_pairs.as_slice(), KeySide::Probe, tuple)? {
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
        Ok(clear_and_dedup_tuples(step.clear_after.as_slice(), current))
    }

    /// Build a deduplicated flat hash-bucket index over `right_table` with zero per-key allocations in loop.
    fn build_hash_buckets<'a, 'p>(
        &mut self,
        step: &'p CompiledJoinStep,
        right_table: &'a RelationSet,
        indexes: &'p ClauseIndexes<'a, 'p>,
    ) -> Result<JoinHashBuckets<'a>, CompareExecError> {
        let right_idx = usize::from(step.right_binding);
        let mut build_slots = vec![BoundRow::Empty; right_idx + 1_usize];
        let mut key_to_bucket: FxHashMap<JoinKey, BucketId> = FxHashMap::with_hasher(FxBuildHasher);
        let mut seen_pair: FxHashSet<JoinBucketRowKey<'a>> = FxHashSet::with_hasher(FxBuildHasher);
        let mut matched: Vec<MatchedJoinRow<'a>> = Vec::with_capacity(right_table.rows.len());
        for row in &right_table.rows {
            if let Some(slot) = build_slots.get_mut(right_idx) {
                *slot = BoundRow::Row(row);
            }
            if pred::eval_all_preds(
                step.right_local_filters.as_slice(),
                build_slots.as_slice(),
                indexes,
                self,
            )? == Flag::Lowered
            {
                continue;
            }
            if let KeyOutcome::Ready(key) =
                eval::eval_join_key(step.key_pairs.as_slice(), KeySide::Build, &build_slots)?
            {
                let next_id = BucketId(key_to_bucket.len());
                let bucket_id = *key_to_bucket.entry(key).or_insert(next_id);
                if seen_pair.insert(JoinBucketRowKey { bucket_id, row }) {
                    matched.push(MatchedJoinRow { bucket_id, row });
                }
            }
        }
        let mut buckets: Vec<Vec<&'a CompareRow>> = vec![Vec::new(); key_to_bucket.len()];
        for entry in matched {
            if let Some(rows_vec) = buckets.get_mut(entry.bucket_id.0) {
                rows_vec.push(entry.row);
            }
        }
        Ok(JoinHashBuckets {
            key_to_bucket,
            buckets,
        })
    }
}

impl<'a, 'p> JoinProbeBuffers<'a, 'p> {
    /// Probe one matched hash bucket against one outer tuple under bounded probe/row budgets.
    fn probe_bucket(
        &mut self,
        step: &'p CompiledJoinStep,
        right_idx: BindingIndex,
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
                ctx::charge_probe(self.budget)?;
                probed_in_bucket = probed_in_bucket.saturating_add(1_usize);
                let prev_total = match self.per_key_probes.get(&probe_key) {
                    Some(&count) => count.0,
                    None => 0_usize,
                };
                ctx::check_key_fanout(
                    self.budget,
                    ProbeCount(prev_total.saturating_add(probed_in_bucket)),
                )?;
            } else {
                self.budget.key_probes =
                    ProbeCount(self.budget.key_probes.0.saturating_add(1_usize));
            }
            if let Some(slot) = self.probe_slots.get_mut(right_idx.0) {
                *slot = BoundRow::Row(matched_row);
            }
            if pred::eval_all_preds(
                step.post_step_filters.as_slice(),
                self.probe_slots.as_slice(),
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
                    ctx::check_intermediate_rows(self.budget, ProbeCount(self.next_rows.len()))?;
                }
            }
        }
        if multi_row_bucket && probed_in_bucket > 0_usize {
            let entry = self
                .per_key_probes
                .entry(probe_key)
                .or_insert(ProbeCount(0_usize));
            *entry = ProbeCount(entry.0.saturating_add(probed_in_bucket));
            ctx::check_key_fanout(self.budget, *entry)?;
        }
        Ok(())
    }
}

/// Execute one hash-indexed equi-join or deduplicated semi-join step over `current`.
pub(super) fn execute_join_step<'a, 'p>(
    step: &'p CompiledJoinStep,
    current: Vec<Vec<BoundRow<'a>>>,
    indexes: &'p ClauseIndexes<'a, 'p>,
    budget: &mut JoinBudget,
) -> Result<Vec<Vec<BoundRow<'a>>>, CompareExecError> {
    if current.is_empty() {
        return Ok(Vec::new());
    }
    let right_table = ctx::lookup_table(indexes.ctx, step.right_relation)?;
    if right_table.rows.is_empty() {
        return Ok(Vec::new());
    }
    if step.mode == JoinStepMode::SemiJoin && step.post_step_filters.is_empty() {
        return budget.run_key_only_semi_join(step, right_table, current, indexes);
    }
    let hash_index = budget.build_hash_buckets(step, right_table, indexes)?;
    if hash_index.key_to_bucket.is_empty() {
        return Ok(Vec::new());
    }
    let right_idx = BindingIndex(usize::from(step.right_binding));
    let mut state = JoinProbeBuffers {
        indexes,
        budget,
        probe_slots: Vec::with_capacity(right_idx.0 + 1_usize),
        per_key_probes: FxHashMap::with_hasher(FxBuildHasher),
        next_rows: Vec::with_capacity(current.len()),
    };
    for tuple in current {
        let KeyOutcome::Ready(probe_key) =
            eval::eval_join_key(step.key_pairs.as_slice(), KeySide::Probe, &tuple)?
        else {
            continue;
        };
        let Some(&bucket_id) = hash_index.key_to_bucket.get(&probe_key) else {
            continue;
        };
        let Some(matches) = hash_index.buckets.get(bucket_id.0) else {
            continue;
        };
        state.probe_bucket(step, right_idx, tuple, probe_key, matches.as_slice())?;
    }
    Ok(clear_and_dedup_tuples(
        step.clear_after.as_slice(),
        state.next_rows,
    ))
}
