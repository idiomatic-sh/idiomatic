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
        /// Key -> `(bucket_id, deduplicated matching row indices in table.rows)`.
        buckets: FxHashMap<JoinKey, (usize, Vec<usize>)>,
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
        /// Key -> `(bucket_id, deduplicated (representative_row_idx, multiplicity) pairs)`.
        buckets: FxHashMap<JoinKey, (usize, Vec<(usize, i64)>)>,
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

/// Build one hoisted `CompiledSubquery` ONCE using only already-built lower-ID indexes.
pub(super) fn build_subquery<'a>(
    spec: &CompiledSubquery,
    ctx: &ExecCtx<'a>,
    subquery_specs: &[CompiledSubquery],
    prior_subqueries: &[BuiltSubquery<'a>],
    cycles: &[CompiledCycleSpec],
    budget: &mut JoinBudget,
) -> Result<BuiltSubquery<'a>, CompareExecError> {
    let view = ClauseIndexes {
        ctx,
        subquery_specs,
        subqueries: prior_subqueries,
        cycles,
    };
    match spec {
        CompiledSubquery::Antijoin(anti) => Ok(BuiltSubquery::Antijoin(build_antijoin(
            anti, &view, budget,
        )?)),
        CompiledSubquery::GroupCount(gc) => Ok(BuiltSubquery::GroupCount(build_group_count(
            gc, &view, budget,
        )?)),
    }
}

/// Per-key deduplicated bucket builder entry for `build_antijoin` (single hash lookup, zero key clones).
struct AntijoinBucketBuild<'a> {
    /// Dense bucket ID assigned on first insertion.
    bucket_id: usize,
    /// Deduplicated candidate row indices.
    rows: Vec<usize>,
    /// Row deduplication set for this key.
    seen: FxHashSet<&'a CompareRow>,
}

/// Record one surviving row into `raw_buckets` in a single hash lookup with zero key clones.
fn record_antijoin_bucket<'a>(
    raw_buckets: &mut FxHashMap<JoinKey, AntijoinBucketBuild<'a>>,
    key: JoinKey,
    row_idx: usize,
    row: &'a CompareRow,
) {
    let next_id = raw_buckets.len();
    let entry = raw_buckets
        .entry(key)
        .or_insert_with(|| AntijoinBucketBuild {
            bucket_id: next_id,
            rows: Vec::new(),
            seen: FxHashSet::default(),
        });
    if entry.seen.insert(row) {
        entry.rows.push(row_idx);
    }
}

/// Per-key deduplicated bucket builder entry for `build_group_count` (single hash lookup, zero key clones).
struct GroupBucketBuild<'a> {
    /// Dense bucket ID assigned on first insertion.
    bucket_id: usize,
    /// Deduplicated `(representative_row_idx, multiplicity)` pairs.
    rows: Vec<(usize, i64)>,
    /// Row -> index inside `rows` map for multiplicity accumulation.
    pos_map: FxHashMap<&'a CompareRow, usize>,
}

/// Record one surviving row into `raw_buckets` in a single hash lookup with zero key clones.
fn record_group_bucket<'a>(
    raw_buckets: &mut FxHashMap<JoinKey, GroupBucketBuild<'a>>,
    key: JoinKey,
    row_idx: usize,
    row: &'a CompareRow,
) {
    let next_id = raw_buckets.len();
    let entry = raw_buckets.entry(key).or_insert_with(|| GroupBucketBuild {
        bucket_id: next_id,
        rows: Vec::new(),
        pos_map: FxHashMap::default(),
    });
    if let Some(&pos) = entry.pos_map.get(row) {
        if let Some((_, mult)) = entry.rows.get_mut(pos) {
            *mult = mult.saturating_add(1_i64);
        }
    } else {
        let pos = entry.rows.len();
        entry.rows.push((row_idx, 1_i64));
        entry.pos_map.extend([(row, pos)]);
    }
}

/// Build the O(M) hash index for a `CompiledAntijoin`.
fn build_antijoin<'a>(
    spec: &CompiledAntijoin,
    indexes: &ClauseIndexes<'a, '_>,
    budget: &mut JoinBudget,
) -> Result<BuiltAntijoin<'a>, CompareExecError> {
    let table = indexes.ctx.table(spec.relation)?;
    let inner_idx = usize::from(spec.inner_binding);
    if spec.correlated == Flag::Lowered {
        for row in &table.rows {
            if eval_local_filters(&spec.inner_local_filters, inner_idx, row, indexes, budget)?
                == Flag::Raised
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
    let mut slots = Vec::with_capacity(inner_idx + 1_usize);
    for _ in 0_usize..=inner_idx {
        slots.push(BoundRow::Empty);
    }
    if spec.residual.is_empty() {
        let mut keys = FxHashSet::default();
        for row in &table.rows {
            if let Some(slot) = slots.get_mut(inner_idx) {
                *slot = BoundRow::Row(row);
            }
            if all_preds_hold(&spec.inner_local_filters, &slots, indexes, budget)? == Flag::Lowered
            {
                continue;
            }
            if let KeyOutcome::Ready(key) = eval_join_key(&spec.key_pairs, KeySide::Build, &slots)?
            {
                keys.extend([key]);
            }
        }
        return Ok(BuiltAntijoin::KeySet { keys });
    }
    let mut raw_buckets: FxHashMap<JoinKey, AntijoinBucketBuild<'a>> = FxHashMap::default();
    for (row_idx, row) in table.rows.iter().enumerate() {
        if let Some(slot) = slots.get_mut(inner_idx) {
            *slot = BoundRow::Row(row);
        }
        if all_preds_hold(&spec.inner_local_filters, &slots, indexes, budget)? == Flag::Lowered {
            continue;
        }
        if let KeyOutcome::Ready(key) = eval_join_key(&spec.key_pairs, KeySide::Build, &slots)? {
            record_antijoin_bucket(&mut raw_buckets, key, row_idx, row);
        }
    }
    let buckets = raw_buckets
        .into_iter()
        .map(|(key, build)| (key, (build.bucket_id, build.rows)))
        .collect();
    Ok(BuiltAntijoin::Buckets { table, buckets })
}

/// Compute the global count for an uncorrelated `CompiledGroupCount`.
fn build_uncorrelated_group_count<'a>(
    spec: &CompiledGroupCount,
    table: &'a RelationTable,
    slots: &mut [BoundRow<'a>],
    indexes: &ClauseIndexes<'a, '_>,
    budget: &mut JoinBudget,
) -> Result<i64, CompareExecError> {
    let inner_idx = usize::from(spec.inner_binding);
    match spec.distinct {
        CompareDistinct::AllRows => {
            let mut total = 0_i64;
            for row in &table.rows {
                if let Some(slot) = slots.get_mut(inner_idx) {
                    *slot = BoundRow::Row(row);
                }
                if all_preds_hold(&spec.inner_local_filters, slots, indexes, budget)?
                    == Flag::Raised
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
                if all_preds_hold(&spec.inner_local_filters, slots, indexes, budget)?
                    == Flag::Lowered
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

/// Build the single-pass O(M) hash-bucketed index for a `CompiledGroupCount`.
fn build_group_count<'a>(
    spec: &CompiledGroupCount,
    indexes: &ClauseIndexes<'a, '_>,
    budget: &mut JoinBudget,
) -> Result<BuiltGroupCount<'a>, CompareExecError> {
    let table = indexes.ctx.table(spec.relation)?;
    let inner_idx = usize::from(spec.inner_binding);
    let mut slots = Vec::with_capacity(inner_idx + 1_usize);
    for _ in 0_usize..=inner_idx {
        slots.push(BoundRow::Empty);
    }

    if spec.correlated == Flag::Lowered {
        let count = build_uncorrelated_group_count(spec, table, &mut slots, indexes, budget)?;
        return Ok(BuiltGroupCount::Uncorrelated { count });
    }

    if spec.residual.is_empty() {
        let counts: FxHashMap<JoinKey, i64> = match spec.distinct {
            CompareDistinct::AllRows => {
                let mut counts: FxHashMap<JoinKey, i64> = FxHashMap::default();
                for row in &table.rows {
                    if let Some(slot) = slots.get_mut(inner_idx) {
                        *slot = BoundRow::Row(row);
                    }
                    if all_preds_hold(&spec.inner_local_filters, &slots, indexes, budget)?
                        == Flag::Lowered
                    {
                        continue;
                    }
                    if let KeyOutcome::Ready(key) =
                        eval_join_key(&spec.key_pairs, KeySide::Build, &slots)?
                    {
                        *counts.entry(key).or_insert(0_i64) += 1_i64;
                    }
                }
                counts
            }
            CompareDistinct::Column(col) => {
                let col_idx = usize::from(col);
                let mut distinct_seen: FxHashMap<JoinKey, FxHashSet<KeyCell>> =
                    FxHashMap::default();
                for row in &table.rows {
                    if let Some(slot) = slots.get_mut(inner_idx) {
                        *slot = BoundRow::Row(row);
                    }
                    if all_preds_hold(&spec.inner_local_filters, &slots, indexes, budget)?
                        == Flag::Lowered
                    {
                        continue;
                    }
                    let Some(cell) = row.cells.get(col_idx) else {
                        return Err(CompareExecError::ColumnOutOfBounds);
                    };
                    if let KeyCellOutcome::Cell(key_cell) = cell_to_key(cell)
                        && let KeyOutcome::Ready(key) =
                            eval_join_key(&spec.key_pairs, KeySide::Build, &slots)?
                    {
                        distinct_seen.entry(key).or_default().extend([key_cell]);
                    }
                }
                distinct_seen
                    .into_iter()
                    .map(|(key, set)| (key, i64::try_from(set.len()).unwrap_or(i64::MAX)))
                    .collect()
            }
        };
        return Ok(BuiltGroupCount::DirectCounts { counts });
    }

    let mut raw_buckets: FxHashMap<JoinKey, GroupBucketBuild<'a>> = FxHashMap::default();
    for (row_idx, row) in table.rows.iter().enumerate() {
        if let Some(slot) = slots.get_mut(inner_idx) {
            *slot = BoundRow::Row(row);
        }
        if all_preds_hold(&spec.inner_local_filters, &slots, indexes, budget)? == Flag::Lowered {
            continue;
        }
        if let KeyOutcome::Ready(key) = eval_join_key(&spec.key_pairs, KeySide::Build, &slots)? {
            record_group_bucket(&mut raw_buckets, key, row_idx, row);
        }
    }
    let buckets = raw_buckets
        .into_iter()
        .map(|(key, build)| (key, (build.bucket_id, build.rows)))
        .collect();
    Ok(BuiltGroupCount::Buckets { table, buckets })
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
    match (spec, built) {
        (CompiledSubquery::Antijoin(anti), BuiltSubquery::Antijoin(idx)) => {
            probe_antijoin(id, anti, idx, outer_rows, indexes, budget)
        }
        (CompiledSubquery::GroupCount(gc), BuiltSubquery::GroupCount(idx)) => {
            probe_group_count(id, gc, idx, outer_rows, indexes, budget)
        }
        _ => Err(CompareExecError::MissingSccIndex),
    }
}

/// Probe a prebuilt `BuiltAntijoin` against one outer row tuple.
fn probe_antijoin(
    id: SubqueryId,
    spec: &CompiledAntijoin,
    built: &BuiltAntijoin<'_>,
    outer_rows: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
    budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    let found = match built {
        BuiltAntijoin::Uncorrelated { any_row } => *any_row,
        BuiltAntijoin::KeySet { keys } => {
            budget.record_key_probe();
            match eval_join_key(&spec.key_pairs, KeySide::Probe, outer_rows)? {
                KeyOutcome::Ready(key) if keys.contains(&key) => Flag::Raised,
                KeyOutcome::Ready(_) | KeyOutcome::Absent => Flag::Lowered,
            }
        }
        BuiltAntijoin::Buckets { table, buckets } => {
            match eval_join_key(&spec.key_pairs, KeySide::Probe, outer_rows)? {
                KeyOutcome::Absent => Flag::Lowered,
                KeyOutcome::Ready(key) => {
                    if let Some((bucket_id, candidates)) = buckets.get(&key) {
                        let inner_idx = usize::from(spec.inner_binding);
                        let mut merged = Vec::with_capacity(inner_idx + 1_usize);
                        for idx in 0_usize..inner_idx {
                            merged.push(outer_rows.get(idx).copied().unwrap_or(BoundRow::Empty));
                        }
                        merged.push(BoundRow::Empty);
                        let multi_row = candidates.len() > 1_usize;
                        let mut matched = Flag::Lowered;
                        for &cand_idx in candidates {
                            if multi_row {
                                budget.record_probe()?;
                                budget.charge_key_bucket(id, *bucket_id)?;
                            } else {
                                budget.record_key_probe();
                            }
                            let Some(cand_row) = table.rows.get(cand_idx) else {
                                continue;
                            };
                            if let Some(slot) = merged.get_mut(inner_idx) {
                                *slot = BoundRow::Row(cand_row);
                            }
                            if all_preds_hold(&spec.residual, &merged, indexes, budget)?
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
            }
        }
    };
    Ok(match spec.polarity {
        ExistencePolarity::Present => found,
        ExistencePolarity::Absent => match found {
            Flag::Raised => Flag::Lowered,
            Flag::Lowered => Flag::Raised,
        },
    })
}

/// Probe a prebuilt `BuiltGroupCount` against one outer row tuple.
fn probe_group_count(
    id: SubqueryId,
    spec: &CompiledGroupCount,
    built: &BuiltGroupCount<'_>,
    outer_rows: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
    budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    let EvalOutcome::Value(EvalValue::Num(rhs_num)) = eval_expr(&spec.rhs, outer_rows)? else {
        return Ok(Flag::Lowered);
    };
    let actual = match built {
        BuiltGroupCount::Uncorrelated { count } => *count,
        BuiltGroupCount::DirectCounts { counts } => {
            budget.record_key_probe();
            match eval_join_key(&spec.key_pairs, KeySide::Probe, outer_rows)? {
                KeyOutcome::Ready(key) => counts.get(&key).copied().unwrap_or(0_i64),
                KeyOutcome::Absent => 0_i64,
            }
        }
        BuiltGroupCount::Buckets { table, buckets } => {
            match eval_join_key(&spec.key_pairs, KeySide::Probe, outer_rows)? {
                KeyOutcome::Absent => 0_i64,
                KeyOutcome::Ready(key) => {
                    if let Some((bucket_id, candidates)) = buckets.get(&key) {
                        count_bucket_matches(
                            GroupBucketProbe {
                                id,
                                bucket_id: *bucket_id,
                                table,
                                candidates,
                            },
                            spec,
                            outer_rows,
                            indexes,
                            budget,
                        )?
                    } else {
                        0_i64
                    }
                }
            }
        }
    };
    Ok(apply_ordering(spec.comparison, actual.cmp(&rhs_num)))
}

/// Bundled bucket identity and slice for `count_bucket_matches`.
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

/// Count matching rows (or distinct values) inside one hash bucket after evaluating residual predicates.
fn count_bucket_matches(
    probe: GroupBucketProbe<'_>,
    spec: &CompiledGroupCount,
    outer_rows: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
    budget: &mut JoinBudget,
) -> Result<i64, CompareExecError> {
    let inner_idx = usize::from(spec.inner_binding);
    let mut merged = Vec::with_capacity(inner_idx + 1_usize);
    for idx in 0_usize..inner_idx {
        merged.push(outer_rows.get(idx).copied().unwrap_or(BoundRow::Empty));
    }
    merged.push(BoundRow::Empty);
    let multi_row = probe.candidates.len() > 1_usize;
    match spec.distinct {
        CompareDistinct::AllRows => {
            let mut total = 0_i64;
            for &(cand_idx, multiplicity) in probe.candidates {
                if multi_row {
                    budget.record_probe()?;
                    budget.charge_key_bucket(probe.id, probe.bucket_id)?;
                } else {
                    budget.record_key_probe();
                }
                let Some(cand_row) = probe.table.rows.get(cand_idx) else {
                    continue;
                };
                if let Some(slot) = merged.get_mut(inner_idx) {
                    *slot = BoundRow::Row(cand_row);
                }
                if all_preds_hold(&spec.residual, &merged, indexes, budget)? == Flag::Raised {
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
                    budget.record_probe()?;
                    budget.charge_key_bucket(probe.id, probe.bucket_id)?;
                } else {
                    budget.record_key_probe();
                }
                let Some(cand_row) = probe.table.rows.get(cand_idx) else {
                    continue;
                };
                if let Some(slot) = merged.get_mut(inner_idx) {
                    *slot = BoundRow::Row(cand_row);
                }
                if all_preds_hold(&spec.residual, &merged, indexes, budget)? == Flag::Lowered {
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
