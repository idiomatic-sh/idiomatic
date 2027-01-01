//! Hash-indexed equi-join and deduplicated semi-join step execution.

use super::super::super::super::errors::ExecError;
#[cfg(test)]
use super::super::super::super::schema::EvalProgram;
use super::super::super::super::schema::{EvalRow, RelationSet};
use super::super::super::ir::schema::{
    BindingIndex, BucketId, CompiledJoinStep, JoinStepMode, ProbeCount,
};
use super::super::constants::{INITIAL_TUPLE_BATCH_CELL_CAP, PROBE_SLOTS_RETAIN_CAP};
use super::super::types::{
    BoundRow, ClauseIndexes, CursorPos, JoinBucketRowKey, JoinBudget, JoinHashBuckets, JoinKey,
    JoinProbeBuffers, KeyOutcome, KeySide, MatchedJoinRow, TupleBatch,
};
use super::{ctx, eval, pred};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::Flag;
use ryo_relations::table::types::Count;

impl<'a> TupleBatch<'a> {
    /// Clear dead binding slots listed in `clear_after` on the row starting at `row_start`.
    fn clear_row_dead_slots(&mut self, row_start: CursorPos, clear_after: &[Count]) {
        for &dead in clear_after {
            let offset = usize::from(dead);
            if offset < self.width.0
                && let Some(slot) = self.cells.get_mut(row_start.0.saturating_add(offset))
            {
                *slot = BoundRow::Empty;
            }
        }
    }

    /// Shrink excessively over-provisioned cell capacity after a highly selective in-place compaction.
    fn shrink_excess_capacity(&mut self) {
        if self.cells.capacity() > INITIAL_TUPLE_BATCH_CELL_CAP
            && self.cells.capacity() > self.cells.len().saturating_mul(4_usize)
        {
            self.cells.shrink_to_fit();
        }
    }

    /// Clear dead bindings listed in `clear_after` and deduplicate surviving tuples in place.
    fn clear_and_dedup(mut self, clear_after: &[Count]) -> Self {
        let width = self.width.0;
        if clear_after.is_empty() || width == 0_usize || self.cells.len() <= width {
            return self;
        }
        let row_count = self.cells.len() / width;
        for row in 0_usize..row_count {
            self.clear_row_dead_slots(CursorPos(row * width), clear_after);
        }
        let mut seen: FxHashSet<&[BoundRow<'a>]> = FxHashSet::with_hasher(FxBuildHasher);
        let mut keep_rows: Vec<usize> =
            Vec::with_capacity(row_count.min(INITIAL_TUPLE_BATCH_CELL_CAP));
        for (row, tuple) in self.cells.chunks_exact(width).enumerate() {
            if seen.insert(tuple) {
                keep_rows.push(row);
            }
        }
        drop(seen);
        let kept_count = keep_rows.len();
        if kept_count < row_count {
            for (write, read) in keep_rows.into_iter().enumerate() {
                if write != read {
                    let read_start = read * width;
                    self.cells
                        .copy_within(read_start..read_start + width, write * width);
                }
            }
            self.cells.truncate(kept_count * width);
        }
        self.shrink_excess_capacity();
        self
    }
}

impl JoinBudget {
    /// Execute a filter-free semi-join step in place against a deduplicated `FxHashSet<JoinKey>`.
    fn run_key_only_semi_join<'a, 'p>(
        &mut self,
        step: &'p CompiledJoinStep,
        right_table: &'a RelationSet,
        mut current: TupleBatch<'a>,
        indexes: &'p ClauseIndexes<'a, 'p>,
    ) -> Result<TupleBatch<'a>, ExecError> {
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
        let width = current.width.0;
        if keys.is_empty() || width == 0_usize {
            return Ok(TupleBatch {
                width: current.width,
                cells: Vec::new(),
            });
        }
        let row_count = current.cells.len() / width;
        let mut write = 0_usize;
        for read in 0_usize..row_count {
            self.key_probes = ProbeCount(self.key_probes.0.saturating_add(1_usize));
            let read_start = read * width;
            let read_end = read_start + width;
            let keep = if let Some(tuple) = current.cells.get(read_start..read_end) {
                match eval::eval_join_key(step.key_pairs.as_slice(), KeySide::Probe, tuple)? {
                    KeyOutcome::Ready(probe_key) => keys.contains(&probe_key),
                    KeyOutcome::Absent => false,
                }
            } else {
                false
            };
            if keep {
                if write != read {
                    current
                        .cells
                        .copy_within(read_start..read_end, write * width);
                }
                write += 1_usize;
            }
        }
        current.cells.truncate(write * width);
        current.shrink_excess_capacity();
        Ok(current)
    }

    /// Execute a 1-to-1 inner join step in place inside `current.cells` without double-buffering.
    fn run_singleton_inner_join_in_place<'a, 'p>(
        &mut self,
        step: &'p CompiledJoinStep,
        right_idx: BindingIndex,
        hash_index: JoinHashBuckets<'a>,
        mut current: TupleBatch<'a>,
        indexes: &'p ClauseIndexes<'a, 'p>,
    ) -> Result<TupleBatch<'a>, ExecError> {
        let width = current.width.0;
        let row_count = current.cells.len() / width;
        let mut write = 0_usize;
        for read in 0_usize..row_count {
            let read_start = read * width;
            let read_end = read_start + width;
            let matched_row = {
                let Some(tuple) = current.cells.get(read_start..read_end) else {
                    continue;
                };
                let KeyOutcome::Ready(probe_key) =
                    eval::eval_join_key(step.key_pairs.as_slice(), KeySide::Probe, tuple)?
                else {
                    continue;
                };
                let Some(&bucket_id) = hash_index.key_to_bucket.get(&probe_key) else {
                    continue;
                };
                let Some(matches) = hash_index.buckets.get(bucket_id.0) else {
                    continue;
                };
                let Some(&row) = matches.first() else {
                    continue;
                };
                row
            };
            self.key_probes = ProbeCount(self.key_probes.0.saturating_add(1_usize));
            if let Some(slot) = current.cells.get_mut(read_start + right_idx.0) {
                *slot = BoundRow::Row(matched_row);
            }
            let keep = if let Some(tuple) = current.cells.get(read_start..read_end) {
                pred::eval_all_preds(step.post_step_filters.as_slice(), tuple, indexes, self)?
                    == Flag::Raised
            } else {
                false
            };
            if keep {
                if write != read {
                    current
                        .cells
                        .copy_within(read_start..read_end, write * width);
                }
                write += 1_usize;
            }
        }
        drop(hash_index);
        current.cells.truncate(write * width);
        current.shrink_excess_capacity();
        Ok(current)
    }

    /// Build a deduplicated flat hash-bucket index over `right_table` with zero per-key allocations in loop.
    fn build_hash_buckets<'a, 'p>(
        &mut self,
        step: &'p CompiledJoinStep,
        right_table: &'a RelationSet,
        indexes: &'p ClauseIndexes<'a, 'p>,
    ) -> Result<JoinHashBuckets<'a>, ExecError> {
        let right_idx = usize::from(step.right_binding);
        let mut build_slots = vec![BoundRow::Empty; right_idx + 1_usize];
        let mut key_to_bucket: FxHashMap<JoinKey, BucketId> = FxHashMap::with_hasher(FxBuildHasher);
        let mut seen_pair: FxHashSet<JoinBucketRowKey<'a>> = FxHashSet::with_hasher(FxBuildHasher);
        let mut matched: Vec<MatchedJoinRow<'a>> =
            Vec::with_capacity(right_table.rows.len().min(INITIAL_TUPLE_BATCH_CELL_CAP));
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
        let mut buckets: Vec<Vec<&'a EvalRow>> = vec![Vec::new(); key_to_bucket.len()];
        let mut all_singleton = Flag::Raised;
        for entry in matched {
            if let Some(rows_vec) = buckets.get_mut(entry.bucket_id.0) {
                if !rows_vec.is_empty() {
                    all_singleton = Flag::Lowered;
                }
                rows_vec.push(entry.row);
            }
        }
        Ok(JoinHashBuckets {
            key_to_bucket,
            buckets,
            all_singleton,
        })
    }
}

impl<'a, 'p> JoinProbeBuffers<'a, 'p> {
    /// Probe one matched hash bucket for a filtered semi-join, returning whether any candidate passed.
    fn probe_semi_join_bucket(
        &mut self,
        step: &'p CompiledJoinStep,
        right_idx: BindingIndex,
        tuple: &[BoundRow<'a>],
        probe_key: JoinKey,
        matches: &[&'a EvalRow],
    ) -> Result<Flag, ExecError> {
        let multi_row_bucket = matches.len() > 1_usize;
        let mut probed_in_bucket = 0_usize;
        let retain_cap = PROBE_SLOTS_RETAIN_CAP
            .max(tuple.len())
            .max(right_idx.0.saturating_add(1_usize));
        self.probe_slots.clear();
        if self.probe_slots.capacity() > retain_cap {
            self.probe_slots.shrink_to(retain_cap);
        }
        self.probe_slots.extend_from_slice(tuple);
        let mut matched = Flag::Lowered;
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
                matched = Flag::Raised;
                break;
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
        Ok(matched)
    }
    /// Probe one matched hash bucket against one outer tuple under bounded probe/row budgets.
    fn probe_bucket(
        &mut self,
        step: &'p CompiledJoinStep,
        right_idx: BindingIndex,
        tuple: &[BoundRow<'a>],
        probe_key: JoinKey,
        matches: &[&'a EvalRow],
    ) -> Result<(), ExecError> {
        let multi_row_bucket = matches.len() > 1_usize;
        let mut probed_in_bucket = 0_usize;
        let retain_cap = PROBE_SLOTS_RETAIN_CAP
            .max(tuple.len())
            .max(right_idx.0.saturating_add(1_usize));
        self.probe_slots.clear();
        if self.probe_slots.capacity() > retain_cap {
            self.probe_slots.shrink_to(retain_cap);
        }
        self.probe_slots.extend_from_slice(tuple);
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
                self.next_cells
                    .extend_from_slice(self.probe_slots.as_slice());
                if multi_row_bucket {
                    let row_count = if self.probe_slots.is_empty() {
                        0_usize
                    } else {
                        self.next_cells.len() / self.probe_slots.len()
                    };
                    ctx::check_intermediate_rows(self.budget, ProbeCount(row_count))?;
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
    mut current: TupleBatch<'a>,
    indexes: &'p ClauseIndexes<'a, 'p>,
    budget: &mut JoinBudget,
) -> Result<TupleBatch<'a>, ExecError> {
    let width = current.width;
    if current.cells.is_empty() || width.0 == 0_usize {
        return Ok(TupleBatch {
            width,
            cells: Vec::new(),
        });
    }
    let right_table = ctx::lookup_table(indexes.ctx, step.right_relation)?;
    if right_table.rows.is_empty() {
        return Ok(TupleBatch {
            width,
            cells: Vec::new(),
        });
    }
    if step.mode == JoinStepMode::SemiJoin && step.post_step_filters.is_empty() {
        let kept = budget.run_key_only_semi_join(step, right_table, current, indexes)?;
        return Ok(kept.clear_and_dedup(step.clear_after.as_slice()));
    }
    let hash_index = budget.build_hash_buckets(step, right_table, indexes)?;
    if hash_index.key_to_bucket.is_empty() {
        return Ok(TupleBatch {
            width,
            cells: Vec::new(),
        });
    }
    let right_idx = BindingIndex(usize::from(step.right_binding));
    if step.mode == JoinStepMode::SemiJoin {
        let mut state = JoinProbeBuffers {
            indexes,
            budget,
            probe_slots: Vec::with_capacity(width.0.max(right_idx.0 + 1_usize)),
            per_key_probes: FxHashMap::with_hasher(FxBuildHasher),
            next_cells: Vec::new(),
        };
        let row_count = current.cells.len() / width.0;
        let mut write = 0_usize;
        for read in 0_usize..row_count {
            let read_start = read * width.0;
            let read_end = read_start + width.0;
            let keep = if let Some(tuple) = current.cells.get(read_start..read_end) {
                if let KeyOutcome::Ready(probe_key) =
                    eval::eval_join_key(step.key_pairs.as_slice(), KeySide::Probe, tuple)?
                    && let Some(&bucket_id) = hash_index.key_to_bucket.get(&probe_key)
                    && let Some(matches) = hash_index.buckets.get(bucket_id.0)
                {
                    state.probe_semi_join_bucket(
                        step,
                        right_idx,
                        tuple,
                        probe_key,
                        matches.as_slice(),
                    )? == Flag::Raised
                } else {
                    false
                }
            } else {
                false
            };
            if keep {
                if write != read {
                    current
                        .cells
                        .copy_within(read_start..read_end, write * width.0);
                }
                write += 1_usize;
            }
        }
        drop(hash_index);
        current.cells.truncate(write * width.0);
        current.shrink_excess_capacity();
        return Ok(current.clear_and_dedup(step.clear_after.as_slice()));
    }
    if hash_index.all_singleton == Flag::Raised && right_idx.0 < width.0 {
        let joined = budget
            .run_singleton_inner_join_in_place(step, right_idx, hash_index, current, indexes)?;
        return Ok(joined.clear_and_dedup(step.clear_after.as_slice()));
    }
    let mut state = JoinProbeBuffers {
        indexes,
        budget,
        probe_slots: Vec::with_capacity(width.0.max(right_idx.0 + 1_usize)),
        per_key_probes: FxHashMap::with_hasher(FxBuildHasher),
        next_cells: Vec::with_capacity(current.cells.len().min(INITIAL_TUPLE_BATCH_CELL_CAP)),
    };
    for tuple in current.cells.chunks_exact(width.0) {
        let KeyOutcome::Ready(probe_key) =
            eval::eval_join_key(step.key_pairs.as_slice(), KeySide::Probe, tuple)?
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
    drop(hash_index);
    drop(current);
    Ok(TupleBatch {
        width,
        cells: state.next_cells,
    }
    .clear_and_dedup(step.clear_after.as_slice()))
}

/// Test-only helper exposing `clear_row_dead_slots` bounds checking directly.
#[cfg(test)]
pub(super) fn clear_row_dead_slots_for_test(
    batch: &mut TupleBatch<'_>,
    row_start: CursorPos,
    clear_after: &[Count],
) {
    batch.clear_row_dead_slots(row_start, clear_after);
}

/// Test-only helper executing a single join step in isolation to verify in-place dense-join reuse.
#[cfg(test)]
pub(super) fn execute_join_step_for_test<'a>(
    program: &EvalProgram,
    step: &CompiledJoinStep,
    current: TupleBatch<'a>,
    tables: &'a [RelationSet],
) -> Result<TupleBatch<'a>, ExecError> {
    let ctx = ctx::build_exec_ctx(program, tables)?;
    let indexes = ClauseIndexes {
        ctx: &ctx,
        subquery_specs: &[],
        subqueries: &[],
        cycles: &[],
    };
    let mut budget = ctx::fresh_join_budget();
    execute_join_step(step, current, &indexes, &mut budget)
}
