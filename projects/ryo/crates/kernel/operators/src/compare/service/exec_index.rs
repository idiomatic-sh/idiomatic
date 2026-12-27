//! Prebuilt Stage-2 relation registry, upfront SCC/subquery index tables, and read-only predicate probing.

use super::super::errors::CompareExecError;
use super::super::schema::{
    CompareProgram, CompareRow, CompiledAntijoin, CompiledCycleSpec, CompiledGroupCount,
    CompiledSubquery, ExistencePolarity, RelationId, RelationTable, SubqueryId,
};
use super::eval::{
    BoundRow, EvalOutcome, EvalValue, JoinKey, KeyCell, KeyCellOutcome, KeyOutcome, KeySide,
    apply_ordering, cell_to_key, eval_expr, eval_join_key,
};
pub(super) use super::exec_budget::JoinBudget;
pub(super) use super::exec_pred::{all_preds_hold, eval_cycle, eval_local_filters};
use super::graph::SccIndex;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::Flag;
use ryo_plan::compare_plan::types::CompareDistinct;
use std::collections::BTreeMap;

/// Validated relation-ID lookup table and upfront SCC index store for one `execute_program` run.
pub(super) struct ExecCtx<'a> {
    /// Dense validated relation tables aligned 1:1 with `CompareProgram::relations`.
    tables: Box<[&'a RelationTable]>,
    /// Prebuilt SCC indexes keyed by `(RelationId, src_col, dst_col)`.
    scc_cache: BTreeMap<(RelationId, usize, usize), SccIndex>,
}

impl<'a> ExecCtx<'a> {
    /// Validate caller-supplied `tables` (rejecting duplicates and missing required relations).
    pub(super) fn new(
        program: &CompareProgram,
        tables: &'a [RelationTable],
    ) -> Result<Self, CompareExecError> {
        let mut by_name: BTreeMap<&'a str, &'a RelationTable> = BTreeMap::new();
        for table in tables {
            if by_name.insert(table.name.as_ref(), table).is_some() {
                return Err(CompareExecError::DuplicateRelation);
            }
        }
        let mut resolved = Vec::with_capacity(program.relations.len());
        for rel_name in &program.relations {
            let Some(&table) = by_name.get(rel_name.as_ref()) else {
                return Err(CompareExecError::MissingRelation);
            };
            resolved.push(table);
        }
        Ok(Self {
            tables: resolved.into_boxed_slice(),
            scc_cache: BTreeMap::new(),
        })
    }

    /// Borrow one validated relation table by its dense `RelationId`.
    pub(super) fn table(&self, id: RelationId) -> Result<&'a RelationTable, CompareExecError> {
        self.tables
            .get(id.0)
            .copied()
            .ok_or(CompareExecError::MissingRelation)
    }

    /// Ensure an SCC index is built and cached for `(edge_relation, src_col, dst_col)`.
    pub(super) fn ensure_scc(
        &mut self,
        edge_relation: RelationId,
        src_col: usize,
        dst_col: usize,
    ) -> Result<(), CompareExecError> {
        let key = (edge_relation, src_col, dst_col);
        if self.scc_cache.contains_key(&key) {
            return Ok(());
        }
        let table = self.table(edge_relation)?;
        let built = SccIndex::build(table, src_col, dst_col)?;
        drop(self.scc_cache.insert(key, built));
        Ok(())
    }

    /// Probe an already-built SCC index, failing loudly if a required index was not prepared.
    pub(super) fn is_cyclic(
        &self,
        edge_relation: RelationId,
        src_col: usize,
        dst_col: usize,
        from: &KeyCell,
        to: &KeyCell,
    ) -> Result<Flag, CompareExecError> {
        let key = (edge_relation, src_col, dst_col);
        let Some(index) = self.scc_cache.get(&key) else {
            return Err(CompareExecError::MissingSccIndex);
        };
        Ok(index.is_cyclic(from, to))
    }
}

/// Prebuilt runtime index for one `CompiledAntijoin`.
pub(super) enum BuiltAntijoin<'a> {
    /// Uncorrelated existential check evaluated once in O(M).
    Uncorrelated {
        /// Whether at least one inner row passed `inner_local_filters`.
        any_row: Flag,
    },
    /// Hash set when no residual correlated predicate exists (O(1) probe).
    KeySet {
        /// Distinct keys present in the filtered inner relation.
        keys: FxHashSet<JoinKey>,
    },
    /// Hash bucket table when residual correlated predicates must be checked per matching key.
    Buckets {
        /// Inner relation table.
        table: &'a RelationTable,
        /// Composite join key -> dense bucket ID indexing `bucket_rows`.
        key_to_bucket: FxHashMap<JoinKey, usize>,
        /// Deduplicated matching row indices per bucket ID.
        bucket_rows: Vec<Vec<usize>>,
    },
}

/// Prebuilt runtime index for one `CompiledGroupCount`.
pub(super) enum BuiltGroupCount<'a> {
    /// Uncorrelated global count computed once in O(M).
    Uncorrelated {
        /// Global count of matching rows (or distinct values).
        count: i64,
    },
    /// Direct hash map `JoinKey -> count` when no residual correlated predicate exists.
    DirectCounts {
        /// Pre-aggregated count per composite join key.
        counts: FxHashMap<JoinKey, i64>,
    },
    /// Hash bucket table when residual correlated predicates must be checked per matching key.
    Buckets {
        /// Inner relation table.
        table: &'a RelationTable,
        /// Composite join key -> dense bucket ID indexing `bucket_rows`.
        key_to_bucket: FxHashMap<JoinKey, usize>,
        /// Deduplicated `(representative_row_idx, multiplicity)` pairs per bucket ID.
        bucket_rows: Vec<Vec<(usize, i64)>>,
    },
}

/// One prebuilt hoisted subquery index (built ONCE per clause execution).
pub(super) enum BuiltSubquery<'a> {
    /// Prebuilt antijoin / semijoin index.
    Antijoin(BuiltAntijoin<'a>),
    /// Prebuilt group-count index.
    GroupCount(BuiltGroupCount<'a>),
}

/// Immutable read-only view over prebuilt SCC and subquery indexes for predicate evaluation.
///
/// Predicate evaluation borrows this view immutably and has zero ability to build indexes per row.
pub(super) struct ClauseIndexes<'a, 'b> {
    /// Validated relation tables and prebuilt SCC cache.
    pub(super) ctx: &'b ExecCtx<'a>,
    /// Compiled subquery specs aligned with `subqueries`.
    pub(super) subquery_specs: &'b [CompiledSubquery],
    /// Upfront prebuilt subquery indexes aligned with `subquery_specs`.
    pub(super) subqueries: &'b [BuiltSubquery<'a>],
    /// Compiled cycle specs aligned with `CompiledCompareClause::cycles`.
    pub(super) cycles: &'b [CompiledCycleSpec],
}

/// Copy `outer_rows[..inner_idx]` into a fresh slot vector with a trailing `BoundRow::Empty` slot.
fn make_merged_slots<'a>(outer_rows: &[BoundRow<'a>], inner_idx: usize) -> Vec<BoundRow<'a>> {
    let copy_len = outer_rows.len().min(inner_idx);
    let mut merged = Vec::with_capacity(inner_idx + 1_usize);
    if let Some(prefix) = outer_rows.get(..copy_len) {
        merged.extend_from_slice(prefix);
    }
    merged.resize(inner_idx + 1_usize, BoundRow::Empty);
    merged
}

/// Stateful upfront builder constructing one `BuiltSubquery` from prior lower-ID indexes.
struct SubqueryBuilder<'a, 'b> {
    /// Read-only view of relation tables, SCC cache, and already-built subqueries.
    indexes: ClauseIndexes<'a, 'b>,
    /// Clause-wide probe budget updated during local-filter evaluation.
    budget: &'b mut JoinBudget,
}

impl<'a> SubqueryBuilder<'a, '_> {
    /// Build the O(M) hash index for a `CompiledAntijoin`.
    fn build_antijoin(
        &mut self,
        spec: &CompiledAntijoin,
    ) -> Result<BuiltAntijoin<'a>, CompareExecError> {
        let table = self.indexes.ctx.table(spec.relation)?;
        let inner_idx = usize::from(spec.inner_binding);
        if spec.correlated == Flag::Lowered {
            for row in &table.rows {
                if eval_local_filters(
                    &spec.inner_local_filters,
                    inner_idx,
                    row,
                    &self.indexes,
                    self.budget,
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
        let mut slots = vec![BoundRow::Empty; inner_idx + 1_usize];
        if spec.residual.is_empty() {
            let mut keys = FxHashSet::default();
            for row in &table.rows {
                if let Some(slot) = slots.get_mut(inner_idx) {
                    *slot = BoundRow::Row(row);
                }
                if all_preds_hold(
                    &spec.inner_local_filters,
                    &slots,
                    &self.indexes,
                    self.budget,
                )? == Flag::Lowered
                {
                    continue;
                }
                if let KeyOutcome::Ready(key) =
                    eval_join_key(&spec.key_pairs, KeySide::Build, &slots)?
                {
                    keys.extend([key]);
                }
            }
            return Ok(BuiltAntijoin::KeySet { keys });
        }
        let mut key_to_bucket: FxHashMap<JoinKey, usize> = FxHashMap::default();
        let mut seen_pair: FxHashSet<(usize, &'a CompareRow)> = FxHashSet::default();
        let mut matched: Vec<(usize, usize)> = Vec::with_capacity(table.rows.len());
        for (row_idx, row) in table.rows.iter().enumerate() {
            if let Some(slot) = slots.get_mut(inner_idx) {
                *slot = BoundRow::Row(row);
            }
            if all_preds_hold(
                &spec.inner_local_filters,
                &slots,
                &self.indexes,
                self.budget,
            )? == Flag::Lowered
            {
                continue;
            }
            if let KeyOutcome::Ready(key) = eval_join_key(&spec.key_pairs, KeySide::Build, &slots)?
            {
                let next_id = key_to_bucket.len();
                let bucket_id = *key_to_bucket.entry(key).or_insert(next_id);
                if seen_pair.insert((bucket_id, row)) {
                    matched.push((bucket_id, row_idx));
                }
            }
        }
        let mut bucket_rows: Vec<Vec<usize>> = vec![Vec::new(); key_to_bucket.len()];
        for (bucket_id, row_idx) in matched {
            if let Some(rows_vec) = bucket_rows.get_mut(bucket_id) {
                rows_vec.push(row_idx);
            }
        }
        Ok(BuiltAntijoin::Buckets {
            table,
            key_to_bucket,
            bucket_rows,
        })
    }

    /// Compute the global count for an uncorrelated `CompiledGroupCount`.
    fn build_uncorrelated_group_count(
        &mut self,
        spec: &CompiledGroupCount,
        table: &'a RelationTable,
    ) -> Result<i64, CompareExecError> {
        let inner_idx = usize::from(spec.inner_binding);
        let mut slots = vec![BoundRow::Empty; inner_idx + 1_usize];
        match spec.distinct {
            CompareDistinct::AllRows => {
                let mut total = 0_i64;
                for row in &table.rows {
                    if let Some(slot) = slots.get_mut(inner_idx) {
                        *slot = BoundRow::Row(row);
                    }
                    if all_preds_hold(
                        &spec.inner_local_filters,
                        &slots,
                        &self.indexes,
                        self.budget,
                    )? == Flag::Raised
                    {
                        total += 1_i64;
                    }
                }
                Ok(total)
            }
            CompareDistinct::Column(col) => {
                let col_idx = usize::from(col);
                let mut seen: FxHashSet<KeyCell> = FxHashSet::default();
                for row in &table.rows {
                    if let Some(slot) = slots.get_mut(inner_idx) {
                        *slot = BoundRow::Row(row);
                    }
                    if all_preds_hold(
                        &spec.inner_local_filters,
                        &slots,
                        &self.indexes,
                        self.budget,
                    )? == Flag::Lowered
                    {
                        continue;
                    }
                    let Some(cell) = row.cells.get(col_idx) else {
                        return Err(CompareExecError::ColumnOutOfBounds);
                    };
                    if let KeyCellOutcome::Cell(key_cell) = cell_to_key(cell) {
                        seen.extend([key_cell]);
                    }
                }
                Ok(i64::try_from(seen.len()).unwrap_or(i64::MAX))
            }
        }
    }

    /// Build direct `JoinKey -> count` totals when a `CompiledGroupCount` has no residual filters.
    fn build_direct_group_counts(
        &mut self,
        spec: &CompiledGroupCount,
        table: &'a RelationTable,
        inner_idx: usize,
        slots: &mut [BoundRow<'a>],
    ) -> Result<FxHashMap<JoinKey, i64>, CompareExecError> {
        match spec.distinct {
            CompareDistinct::AllRows => {
                let mut counts: FxHashMap<JoinKey, i64> = FxHashMap::default();
                for row in &table.rows {
                    if let Some(slot) = slots.get_mut(inner_idx) {
                        *slot = BoundRow::Row(row);
                    }
                    if all_preds_hold(&spec.inner_local_filters, slots, &self.indexes, self.budget)?
                        == Flag::Lowered
                    {
                        continue;
                    }
                    if let KeyOutcome::Ready(key) =
                        eval_join_key(&spec.key_pairs, KeySide::Build, slots)?
                    {
                        *counts.entry(key).or_insert(0_i64) += 1_i64;
                    }
                }
                Ok(counts)
            }
            CompareDistinct::Column(col) => {
                let col_idx = usize::from(col);
                let mut distinct_seen: FxHashMap<JoinKey, FxHashSet<KeyCell>> =
                    FxHashMap::default();
                for row in &table.rows {
                    if let Some(slot) = slots.get_mut(inner_idx) {
                        *slot = BoundRow::Row(row);
                    }
                    if all_preds_hold(&spec.inner_local_filters, slots, &self.indexes, self.budget)?
                        == Flag::Lowered
                    {
                        continue;
                    }
                    let Some(cell) = row.cells.get(col_idx) else {
                        return Err(CompareExecError::ColumnOutOfBounds);
                    };
                    if let KeyCellOutcome::Cell(key_cell) = cell_to_key(cell)
                        && let KeyOutcome::Ready(key) =
                            eval_join_key(&spec.key_pairs, KeySide::Build, slots)?
                    {
                        distinct_seen.entry(key).or_default().extend([key_cell]);
                    }
                }
                Ok(distinct_seen
                    .into_iter()
                    .map(|(key, set)| (key, i64::try_from(set.len()).unwrap_or(i64::MAX)))
                    .collect())
            }
        }
    }

    /// Build the single-pass O(M) hash-bucketed index for a `CompiledGroupCount`.
    fn build_group_count(
        &mut self,
        spec: &CompiledGroupCount,
    ) -> Result<BuiltGroupCount<'a>, CompareExecError> {
        let table = self.indexes.ctx.table(spec.relation)?;
        if spec.correlated == Flag::Lowered {
            let count = self.build_uncorrelated_group_count(spec, table)?;
            return Ok(BuiltGroupCount::Uncorrelated { count });
        }
        let inner_idx = usize::from(spec.inner_binding);
        let mut slots = vec![BoundRow::Empty; inner_idx + 1_usize];
        if spec.residual.is_empty() {
            let counts = self.build_direct_group_counts(spec, table, inner_idx, &mut slots)?;
            return Ok(BuiltGroupCount::DirectCounts { counts });
        }

        let mut key_to_bucket: FxHashMap<JoinKey, usize> = FxHashMap::default();
        let mut pair_pos: FxHashMap<(usize, &'a CompareRow), usize> = FxHashMap::default();
        let mut entries: Vec<(usize, usize, i64)> = Vec::with_capacity(table.rows.len());
        for (row_idx, row) in table.rows.iter().enumerate() {
            if let Some(slot) = slots.get_mut(inner_idx) {
                *slot = BoundRow::Row(row);
            }
            if all_preds_hold(
                &spec.inner_local_filters,
                &slots,
                &self.indexes,
                self.budget,
            )? == Flag::Lowered
            {
                continue;
            }
            if let KeyOutcome::Ready(key) = eval_join_key(&spec.key_pairs, KeySide::Build, &slots)?
            {
                let next_id = key_to_bucket.len();
                let bucket_id = *key_to_bucket.entry(key).or_insert(next_id);
                if let Some(&pos) = pair_pos.get(&(bucket_id, row)) {
                    if let Some((_, _, mult)) = entries.get_mut(pos) {
                        *mult = mult.saturating_add(1_i64);
                    }
                } else {
                    let pos = entries.len();
                    entries.push((bucket_id, row_idx, 1_i64));
                    pair_pos.extend([((bucket_id, row), pos)]);
                }
            }
        }
        let mut bucket_rows: Vec<Vec<(usize, i64)>> = vec![Vec::new(); key_to_bucket.len()];
        for (bucket_id, row_idx, mult) in entries {
            if let Some(rows_vec) = bucket_rows.get_mut(bucket_id) {
                rows_vec.push((row_idx, mult));
            }
        }
        Ok(BuiltGroupCount::Buckets {
            table,
            key_to_bucket,
            bucket_rows,
        })
    }
}

/// Build one hoisted `CompiledSubquery` ONCE using only already-built lower-ID indexes.
pub(super) fn build_subquery<'a>(
    spec: &CompiledSubquery,
    ctx: &ExecCtx<'a>,
    subquery_specs: &[CompiledSubquery],
    prior_subqueries: &[BuiltSubquery<'a>],
    cycles: &[CompiledCycleSpec],
    budget: &mut JoinBudget,
) -> Result<BuiltSubquery<'a>, CompareExecError> {
    let mut builder = SubqueryBuilder {
        indexes: ClauseIndexes {
            ctx,
            subquery_specs,
            subqueries: prior_subqueries,
            cycles,
        },
        budget,
    };
    match spec {
        CompiledSubquery::Antijoin(anti) => {
            Ok(BuiltSubquery::Antijoin(builder.build_antijoin(anti)?))
        }
        CompiledSubquery::GroupCount(gc) => {
            Ok(BuiltSubquery::GroupCount(builder.build_group_count(gc)?))
        }
    }
}

/// Bundled bucket identity and slice for `SubqueryProber::count_bucket_matches`.
#[derive(Clone, Copy)]
struct GroupBucketProbe<'a> {
    /// Owning hoisted subquery identifier.
    id: SubqueryId,
    /// Dense per-key bucket identifier inside `BuiltGroupCount::Buckets`.
    bucket_id: usize,
    /// Inner relation table referenced by candidate row indices.
    table: &'a RelationTable,
    /// Deduplicated `(row_idx, multiplicity)` candidates for the matched key.
    candidates: &'a [(usize, i64)],
}

/// Stateful read-only prober for prebuilt hoisted subquery indexes.
struct SubqueryProber<'a, 'b> {
    /// Immutable view of all prebuilt clause indexes.
    indexes: &'b ClauseIndexes<'a, 'b>,
    /// Clause-wide probe budget.
    budget: &'b mut JoinBudget,
}

impl SubqueryProber<'_, '_> {
    /// Probe a prebuilt `BuiltAntijoin` against one outer row tuple.
    fn probe_antijoin(
        &mut self,
        id: SubqueryId,
        spec: &CompiledAntijoin,
        built: &BuiltAntijoin<'_>,
        outer_rows: &[BoundRow<'_>],
    ) -> Result<Flag, CompareExecError> {
        let found = match built {
            BuiltAntijoin::Uncorrelated { any_row } => *any_row,
            BuiltAntijoin::KeySet { keys } => {
                self.budget.record_key_probe();
                match eval_join_key(&spec.key_pairs, KeySide::Probe, outer_rows)? {
                    KeyOutcome::Ready(key) if keys.contains(&key) => Flag::Raised,
                    KeyOutcome::Ready(_) | KeyOutcome::Absent => Flag::Lowered,
                }
            }
            BuiltAntijoin::Buckets {
                table,
                key_to_bucket,
                bucket_rows,
            } => match eval_join_key(&spec.key_pairs, KeySide::Probe, outer_rows)? {
                KeyOutcome::Absent => Flag::Lowered,
                KeyOutcome::Ready(key) => {
                    if let Some(&bucket_id) = key_to_bucket.get(&key)
                        && let Some(candidates) = bucket_rows.get(bucket_id)
                    {
                        let inner_idx = usize::from(spec.inner_binding);
                        let mut merged = make_merged_slots(outer_rows, inner_idx);
                        let multi_row = candidates.len() > 1_usize;
                        let mut matched = Flag::Lowered;
                        for &cand_idx in candidates {
                            if multi_row {
                                self.budget.record_probe()?;
                                self.budget.charge_key_bucket(id, bucket_id)?;
                            } else {
                                self.budget.record_key_probe();
                            }
                            let Some(cand_row) = table.rows.get(cand_idx) else {
                                continue;
                            };
                            if let Some(slot) = merged.get_mut(inner_idx) {
                                *slot = BoundRow::Row(cand_row);
                            }
                            if all_preds_hold(&spec.residual, &merged, self.indexes, self.budget)?
                                == Flag::Raised
                            {
                                matched = Flag::Raised;
                                break;
                            }
                        }
                        matched
                    } else {
                        Flag::Lowered
                    }
                }
            },
        };
        Ok(match spec.polarity {
            ExistencePolarity::Present => found,
            ExistencePolarity::Absent => match found {
                Flag::Raised => Flag::Lowered,
                Flag::Lowered => Flag::Raised,
            },
        })
    }

    /// Count matching rows (or distinct values) inside one hash bucket after evaluating residual predicates.
    fn count_bucket_matches(
        &mut self,
        probe: GroupBucketProbe<'_>,
        spec: &CompiledGroupCount,
        outer_rows: &[BoundRow<'_>],
    ) -> Result<i64, CompareExecError> {
        let inner_idx = usize::from(spec.inner_binding);
        let mut merged = make_merged_slots(outer_rows, inner_idx);
        let multi_row = probe.candidates.len() > 1_usize;
        match spec.distinct {
            CompareDistinct::AllRows => {
                let mut total = 0_i64;
                for &(cand_idx, multiplicity) in probe.candidates {
                    if multi_row {
                        self.budget.record_probe()?;
                        self.budget.charge_key_bucket(probe.id, probe.bucket_id)?;
                    } else {
                        self.budget.record_key_probe();
                    }
                    let Some(cand_row) = probe.table.rows.get(cand_idx) else {
                        continue;
                    };
                    if let Some(slot) = merged.get_mut(inner_idx) {
                        *slot = BoundRow::Row(cand_row);
                    }
                    if all_preds_hold(&spec.residual, &merged, self.indexes, self.budget)?
                        == Flag::Raised
                    {
                        total = total.saturating_add(multiplicity);
                    }
                }
                Ok(total)
            }
            CompareDistinct::Column(col) => {
                let col_idx = usize::from(col);
                let mut seen: FxHashSet<KeyCell> = FxHashSet::default();
                for &(cand_idx, _) in probe.candidates {
                    if multi_row {
                        self.budget.record_probe()?;
                        self.budget.charge_key_bucket(probe.id, probe.bucket_id)?;
                    } else {
                        self.budget.record_key_probe();
                    }
                    let Some(cand_row) = probe.table.rows.get(cand_idx) else {
                        continue;
                    };
                    if let Some(slot) = merged.get_mut(inner_idx) {
                        *slot = BoundRow::Row(cand_row);
                    }
                    if all_preds_hold(&spec.residual, &merged, self.indexes, self.budget)?
                        == Flag::Lowered
                    {
                        continue;
                    }
                    let Some(cell) = cand_row.cells.get(col_idx) else {
                        return Err(CompareExecError::ColumnOutOfBounds);
                    };
                    if let KeyCellOutcome::Cell(key_cell) = cell_to_key(cell) {
                        seen.extend([key_cell]);
                    }
                }
                Ok(i64::try_from(seen.len()).unwrap_or(i64::MAX))
            }
        }
    }

    /// Probe a prebuilt `BuiltGroupCount` against one outer row tuple.
    fn probe_group_count(
        &mut self,
        id: SubqueryId,
        spec: &CompiledGroupCount,
        built: &BuiltGroupCount<'_>,
        outer_rows: &[BoundRow<'_>],
    ) -> Result<Flag, CompareExecError> {
        let EvalOutcome::Value(EvalValue::Num(rhs_num)) = eval_expr(&spec.rhs, outer_rows)? else {
            return Ok(Flag::Lowered);
        };
        let actual = match built {
            BuiltGroupCount::Uncorrelated { count } => *count,
            BuiltGroupCount::DirectCounts { counts } => {
                self.budget.record_key_probe();
                match eval_join_key(&spec.key_pairs, KeySide::Probe, outer_rows)? {
                    KeyOutcome::Ready(key) => match counts.get(&key) {
                        Some(&count) => count,
                        None => 0_i64,
                    },
                    KeyOutcome::Absent => 0_i64,
                }
            }
            BuiltGroupCount::Buckets {
                table,
                key_to_bucket,
                bucket_rows,
            } => match eval_join_key(&spec.key_pairs, KeySide::Probe, outer_rows)? {
                KeyOutcome::Absent => 0_i64,
                KeyOutcome::Ready(key) => {
                    if let Some(&bucket_id) = key_to_bucket.get(&key)
                        && let Some(candidates) = bucket_rows.get(bucket_id)
                    {
                        self.count_bucket_matches(
                            GroupBucketProbe {
                                id,
                                bucket_id,
                                table,
                                candidates,
                            },
                            spec,
                            outer_rows,
                        )?
                    } else {
                        0_i64
                    }
                }
            },
        };
        Ok(apply_ordering(spec.comparison, actual.cmp(&rhs_num)))
    }
}

/// Probe one prebuilt hoisted subquery index by `SubqueryId`.
pub(super) fn probe_subquery(
    id: SubqueryId,
    outer_rows: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
    budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    let (Some(spec), Some(built)) = (
        indexes.subquery_specs.get(id.0),
        indexes.subqueries.get(id.0),
    ) else {
        return Err(CompareExecError::MissingSccIndex);
    };
    let mut prober = SubqueryProber { indexes, budget };
    match (spec, built) {
        (CompiledSubquery::Antijoin(anti), BuiltSubquery::Antijoin(idx)) => {
            prober.probe_antijoin(id, anti, idx, outer_rows)
        }
        (CompiledSubquery::GroupCount(gc), BuiltSubquery::GroupCount(idx)) => {
            prober.probe_group_count(id, gc, idx, outer_rows)
        }
        _ => Err(CompareExecError::MissingSccIndex),
    }
}
