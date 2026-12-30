//! Upfront O(M) hash-index builders for hoisted antijoin, semijoin, and group-count subqueries.

use super::super::super::super::errors::CompareExecError;
use super::super::super::super::schema::RelationSet;
use super::super::super::ir::schema::{
    BindingIndex, BucketId, CompiledAntijoin, CompiledCycleSpec, CompiledGroupCount,
    CompiledSubquery, RowIndex, ScalarInt,
};
use super::super::types::{
    BoundRow, BucketRowEntry, BucketRowKey, BuiltAntijoin, BuiltGroupCount, BuiltSubquery,
    ClauseIndexes, DistinctBucketCell, ExecCtx, JoinBudget, JoinKey, KeyCell, KeyCellOutcome,
    KeyOutcome, KeySide, MatchedBucketCount, MatchedBucketRow,
};
use super::{ctx, eval, ops, pred};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::Flag;
use ryo_plan::compare_plan::types::CompareDistinct;

impl JoinBudget {
    /// Build an upfront O(M) hash index for one `CompiledAntijoin`.
    fn build_antijoin<'a, 'p>(
        &mut self,
        spec: &'p CompiledAntijoin,
        indexes: &'p ClauseIndexes<'a, 'p>,
    ) -> Result<BuiltAntijoin<'a>, CompareExecError> {
        let table = ctx::lookup_table(indexes.ctx, spec.relation)?;
        let inner_idx = BindingIndex(usize::from(spec.inner_binding));
        if spec.correlated == Flag::Lowered {
            for row in &table.rows {
                if pred::eval_local_filters(
                    spec.inner_local_filters.as_slice(),
                    inner_idx,
                    row,
                    indexes,
                    self,
                )? == Flag::Raised
                {
                    return Ok(BuiltAntijoin::Uncorrelated {
                        any_row: Flag::Raised,
                    });
                }
            }
            return Ok(BuiltAntijoin::Uncorrelated {
                any_row: Flag::Lowered,
            });
        }
        let mut slots = vec![BoundRow::Empty; inner_idx.0 + 1_usize];
        if spec.residual.is_empty() {
            let mut keys = FxHashSet::with_hasher(FxBuildHasher);
            for row in &table.rows {
                if let Some(slot) = slots.get_mut(inner_idx.0) {
                    *slot = BoundRow::Row(row);
                }
                if pred::eval_all_preds(
                    spec.inner_local_filters.as_slice(),
                    slots.as_slice(),
                    indexes,
                    self,
                )? == Flag::Lowered
                {
                    continue;
                }
                if let KeyOutcome::Ready(key) =
                    eval::eval_join_key(spec.key_pairs.as_slice(), KeySide::Build, &slots)?
                {
                    keys.extend([key]);
                }
            }
            return Ok(BuiltAntijoin::KeySet { keys });
        }
        let mut key_to_bucket: FxHashMap<JoinKey, BucketId> = FxHashMap::with_hasher(FxBuildHasher);
        let mut seen_pair: FxHashSet<BucketRowKey<'a>> = FxHashSet::with_hasher(FxBuildHasher);
        let mut matched: Vec<MatchedBucketRow> = Vec::with_capacity(table.rows.len());
        for (row_idx, row) in table.rows.iter().enumerate() {
            if let Some(slot) = slots.get_mut(inner_idx.0) {
                *slot = BoundRow::Row(row);
            }
            if pred::eval_all_preds(
                spec.inner_local_filters.as_slice(),
                slots.as_slice(),
                indexes,
                self,
            )? == Flag::Lowered
            {
                continue;
            }
            if let KeyOutcome::Ready(key) =
                eval::eval_join_key(spec.key_pairs.as_slice(), KeySide::Build, &slots)?
            {
                let next_id = BucketId(key_to_bucket.len());
                let bucket_id = *key_to_bucket.entry(key).or_insert(next_id);
                if seen_pair.insert(BucketRowKey { bucket_id, row }) {
                    matched.push(MatchedBucketRow {
                        bucket_id,
                        row_index: RowIndex(row_idx),
                    });
                }
            }
        }
        let mut bucket_rows: Vec<Vec<RowIndex>> = vec![Vec::new(); key_to_bucket.len()];
        for entry in matched {
            if let Some(rows_vec) = bucket_rows.get_mut(entry.bucket_id.0) {
                rows_vec.push(entry.row_index);
            }
        }
        Ok(BuiltAntijoin::Buckets {
            table,
            key_to_bucket,
            bucket_rows,
        })
    }

    /// Compute an uncorrelated global count once in O(M).
    fn compute_uncorrelated_count<'a, 'p>(
        &mut self,
        spec: &'p CompiledGroupCount,
        table: &'a RelationSet,
        indexes: &'p ClauseIndexes<'a, 'p>,
    ) -> Result<ScalarInt, CompareExecError> {
        let inner_idx = usize::from(spec.inner_binding);
        let mut slots = vec![BoundRow::Empty; inner_idx + 1_usize];
        match spec.distinct {
            CompareDistinct::AllRows => {
                let mut total = 0_i64;
                for row in &table.rows {
                    if let Some(slot) = slots.get_mut(inner_idx) {
                        *slot = BoundRow::Row(row);
                    }
                    if pred::eval_all_preds(
                        spec.inner_local_filters.as_slice(),
                        slots.as_slice(),
                        indexes,
                        self,
                    )? == Flag::Raised
                    {
                        total += 1_i64;
                    }
                }
                Ok(ScalarInt(total))
            }
            CompareDistinct::Column(col) => {
                let col_idx = usize::from(col);
                let mut seen: FxHashSet<KeyCell> = FxHashSet::with_hasher(FxBuildHasher);
                for row in &table.rows {
                    if let Some(slot) = slots.get_mut(inner_idx) {
                        *slot = BoundRow::Row(row);
                    }
                    if pred::eval_all_preds(
                        spec.inner_local_filters.as_slice(),
                        slots.as_slice(),
                        indexes,
                        self,
                    )? == Flag::Lowered
                    {
                        continue;
                    }
                    let Some(cell) = row.cells.get(col_idx) else {
                        return Err(CompareExecError::ColumnOutOfBounds);
                    };
                    if let KeyCellOutcome::Cell(key_cell) = ops::cell_to_key_cell(cell) {
                        seen.extend([key_cell]);
                    }
                }
                match i64::try_from(seen.len()) {
                    Ok(count) => Ok(ScalarInt(count)),
                    Err(_) => Err(CompareExecError::JoinExplosion),
                }
            }
        }
    }

    /// Build direct `JoinKey -> ScalarInt` counts for a residual-free `CompiledGroupCount`.
    fn compute_direct_group_counts<'a, 'p>(
        &mut self,
        spec: &'p CompiledGroupCount,
        table: &'a RelationSet,
        inner_idx: BindingIndex,
        indexes: &'p ClauseIndexes<'a, 'p>,
    ) -> Result<FxHashMap<JoinKey, ScalarInt>, CompareExecError> {
        let mut slots = vec![BoundRow::Empty; inner_idx.0 + 1_usize];
        match spec.distinct {
            CompareDistinct::AllRows => {
                let mut counts: FxHashMap<JoinKey, ScalarInt> =
                    FxHashMap::with_hasher(FxBuildHasher);
                for row in &table.rows {
                    if let Some(slot) = slots.get_mut(inner_idx.0) {
                        *slot = BoundRow::Row(row);
                    }
                    if pred::eval_all_preds(
                        spec.inner_local_filters.as_slice(),
                        slots.as_slice(),
                        indexes,
                        self,
                    )? == Flag::Lowered
                    {
                        continue;
                    }
                    if let KeyOutcome::Ready(key) =
                        eval::eval_join_key(spec.key_pairs.as_slice(), KeySide::Build, &slots)?
                    {
                        let entry = counts.entry(key).or_insert(ScalarInt(0_i64));
                        *entry = ScalarInt(entry.0 + 1_i64);
                    }
                }
                Ok(counts)
            }
            CompareDistinct::Column(col) => {
                let col_idx = usize::from(col);
                let mut key_to_bucket: FxHashMap<JoinKey, BucketId> =
                    FxHashMap::with_hasher(FxBuildHasher);
                let mut seen_distinct: FxHashSet<DistinctBucketCell> =
                    FxHashSet::with_hasher(FxBuildHasher);
                let mut bucket_counts: Vec<ScalarInt> = Vec::with_capacity(table.rows.len());
                for row in &table.rows {
                    if let Some(slot) = slots.get_mut(inner_idx.0) {
                        *slot = BoundRow::Row(row);
                    }
                    if pred::eval_all_preds(
                        spec.inner_local_filters.as_slice(),
                        slots.as_slice(),
                        indexes,
                        self,
                    )? == Flag::Lowered
                    {
                        continue;
                    }
                    let Some(cell) = row.cells.get(col_idx) else {
                        return Err(CompareExecError::ColumnOutOfBounds);
                    };
                    if let KeyCellOutcome::Cell(key_cell) = ops::cell_to_key_cell(cell)
                        && let KeyOutcome::Ready(key) =
                            eval::eval_join_key(spec.key_pairs.as_slice(), KeySide::Build, &slots)?
                    {
                        let next_id = BucketId(key_to_bucket.len());
                        let bucket_id = *key_to_bucket.entry(key).or_insert(next_id);
                        if bucket_counts.len() <= bucket_id.0 {
                            bucket_counts.push(ScalarInt(0_i64));
                        }
                        if seen_distinct.insert(DistinctBucketCell {
                            bucket_id,
                            cell: key_cell,
                        }) && let Some(slot) = bucket_counts.get_mut(bucket_id.0)
                        {
                            *slot = ScalarInt(slot.0 + 1_i64);
                        }
                    }
                }
                let mut out =
                    FxHashMap::with_capacity_and_hasher(key_to_bucket.len(), FxBuildHasher);
                for (key, bucket_id) in key_to_bucket {
                    let count = match bucket_counts.get(bucket_id.0) {
                        Some(&val) => val,
                        None => ScalarInt(0_i64),
                    };
                    out.extend([(key, count)]);
                }
                Ok(out)
            }
        }
    }

    /// Build an upfront O(M) hash-bucketed index for one `CompiledGroupCount`.
    fn build_group_count<'a, 'p>(
        &mut self,
        spec: &'p CompiledGroupCount,
        indexes: &'p ClauseIndexes<'a, 'p>,
    ) -> Result<BuiltGroupCount<'a>, CompareExecError> {
        let table = ctx::lookup_table(indexes.ctx, spec.relation)?;
        if spec.correlated == Flag::Lowered {
            let count = self.compute_uncorrelated_count(spec, table, indexes)?;
            return Ok(BuiltGroupCount::Uncorrelated { count });
        }
        let inner_idx = BindingIndex(usize::from(spec.inner_binding));
        if spec.residual.is_empty() {
            let counts = self.compute_direct_group_counts(spec, table, inner_idx, indexes)?;
            return Ok(BuiltGroupCount::DirectCounts { counts });
        }
        let mut slots = vec![BoundRow::Empty; inner_idx.0 + 1_usize];
        let mut key_to_bucket: FxHashMap<JoinKey, BucketId> = FxHashMap::with_hasher(FxBuildHasher);
        let mut pair_pos: FxHashMap<BucketRowKey<'a>, RowIndex> =
            FxHashMap::with_hasher(FxBuildHasher);
        let mut entries: Vec<MatchedBucketCount> = Vec::with_capacity(table.rows.len());
        for (row_idx, row) in table.rows.iter().enumerate() {
            if let Some(slot) = slots.get_mut(inner_idx.0) {
                *slot = BoundRow::Row(row);
            }
            if pred::eval_all_preds(
                spec.inner_local_filters.as_slice(),
                slots.as_slice(),
                indexes,
                self,
            )? == Flag::Lowered
            {
                continue;
            }
            if let KeyOutcome::Ready(key) =
                eval::eval_join_key(spec.key_pairs.as_slice(), KeySide::Build, &slots)?
            {
                let next_id = BucketId(key_to_bucket.len());
                let bucket_id = *key_to_bucket.entry(key).or_insert(next_id);
                let pair_key = BucketRowKey { bucket_id, row };
                if let Some(&pos) = pair_pos.get(&pair_key) {
                    if let Some(item) = entries.get_mut(pos.0) {
                        item.multiplicity = ScalarInt(item.multiplicity.0.saturating_add(1_i64));
                    }
                } else {
                    let pos = RowIndex(entries.len());
                    entries.push(MatchedBucketCount {
                        bucket_id,
                        row_index: RowIndex(row_idx),
                        multiplicity: ScalarInt(1_i64),
                    });
                    pair_pos.extend([(pair_key, pos)]);
                }
            }
        }
        let mut bucket_rows: Vec<Vec<BucketRowEntry>> = vec![Vec::new(); key_to_bucket.len()];
        for entry in entries {
            if let Some(rows_vec) = bucket_rows.get_mut(entry.bucket_id.0) {
                rows_vec.push(BucketRowEntry {
                    row_index: entry.row_index,
                    multiplicity: entry.multiplicity,
                });
            }
        }
        Ok(BuiltGroupCount::Buckets {
            table,
            key_to_bucket,
            bucket_rows,
        })
    }
}

/// Build one hoisted `BuiltSubquery` once using only already-built lower-ID indexes.
pub(super) fn build_subquery<'a>(
    spec: &CompiledSubquery,
    exec_ctx: &ExecCtx<'a>,
    subquery_specs: &[CompiledSubquery],
    prior_subqueries: &[BuiltSubquery<'a>],
    cycles: &[CompiledCycleSpec],
    budget: &mut JoinBudget,
) -> Result<BuiltSubquery<'a>, CompareExecError> {
    let indexes = ClauseIndexes {
        ctx: exec_ctx,
        subquery_specs,
        subqueries: prior_subqueries,
        cycles,
    };
    match spec {
        CompiledSubquery::Antijoin(anti) => Ok(BuiltSubquery::Antijoin(
            budget.build_antijoin(anti, &indexes)?,
        )),
        CompiledSubquery::GroupCount(gc) => Ok(BuiltSubquery::GroupCount(
            budget.build_group_count(gc, &indexes)?,
        )),
    }
}
