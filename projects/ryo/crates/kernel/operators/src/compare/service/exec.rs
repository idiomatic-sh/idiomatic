//! Hash-indexed Stage-2 execution engine: equi-joins, semi-joins, hoisted indexes, and deterministic hits.

use super::super::errors::CompareExecError;
use super::super::schema::{
    CompareCell, CompareHit, CompareProgram, CompareRow, CompiledCompareClause, CompiledEmitField,
    CompiledJoinStep, CycleId, HitSpan, JoinStepMode, RelationTable, SubqueryId,
};
use super::eval::{BoundRow, EvalOutcome, JoinKey, KeyOutcome, KeySide, eval_expr, eval_join_key};
use super::exec_index::{
    BuiltSubquery, ClauseIndexes, ExecCtx, JoinBudget, all_preds_hold, build_subquery, eval_cycle,
    eval_local_filters, probe_subquery,
};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{ByteSpan, Flag};
use ryo_plan::compare_plan::types::CompareEmitAnchor;
use ryo_table::table::types::Count;

/// Execution counters recording upfront index builds and probe counts for complexity verification.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExecStats {
    /// Total number of hoisted subquery indexes constructed during execution.
    pub(crate) subquery_builds: usize,
    /// Total O(1) key-only probes (deduplicated semi-joins, `KeySet`, `DirectCounts`).
    pub(crate) key_probes: usize,
    /// Total multi-row bucket candidate probes (filtered semi-joins, inner joins, residual buckets).
    pub(crate) bucket_probes: usize,
}

/// Clear dead binding slots in `tuple`.
#[inline]
fn clear_dead_slots(tuple: &mut [BoundRow<'_>], clear_after: &[Count]) {
    for &dead in clear_after {
        if let Some(slot) = tuple.get_mut(usize::from(dead)) {
            *slot = BoundRow::Empty;
        }
    }
}

/// Clear bindings in `clear_after` and deduplicate surviving tuples before downstream expansion.
fn clear_and_dedup_tuples<'a>(
    clear_after: &[Count],
    tuples: Vec<Vec<BoundRow<'a>>>,
) -> Vec<Vec<BoundRow<'a>>> {
    if clear_after.is_empty() || tuples.len() <= 1_usize {
        return tuples;
    }
    let mut seen: FxHashSet<Box<[BoundRow<'a>]>> = FxHashSet::default();
    let mut deduped = Vec::with_capacity(tuples.len());
    for mut tuple in tuples {
        clear_dead_slots(&mut tuple, clear_after);
        let key: Box<[BoundRow<'a>]> = tuple.as_slice().into();
        if seen.insert(key) {
            deduped.push(tuple);
        }
    }
    deduped
}

/// Execute a pure key-only semi-join step using a deduplicated `FxHashSet<JoinKey>`.
fn execute_key_only_semi_join<'a>(
    step: &CompiledJoinStep,
    right_table: &'a RelationTable,
    current: Vec<Vec<BoundRow<'a>>>,
    indexes: &ClauseIndexes<'a, '_>,
    budget: &mut JoinBudget,
) -> Result<Vec<Vec<BoundRow<'a>>>, CompareExecError> {
    let right_idx = usize::from(step.right_binding);
    let mut build_slots = Vec::with_capacity(right_idx + 1_usize);
    for _ in 0_usize..=right_idx {
        build_slots.push(BoundRow::Empty);
    }
    let mut keys: FxHashSet<JoinKey> = FxHashSet::default();
    for row in &right_table.rows {
        if let Some(slot) = build_slots.get_mut(right_idx) {
            *slot = BoundRow::Row(row);
        }
        if all_preds_hold(&step.right_local_filters, &build_slots, indexes, budget)?
            == Flag::Lowered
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
    let mut next_rows = Vec::with_capacity(current.len());
    for tuple in current {
        budget.record_key_probe();
        let KeyOutcome::Ready(probe_key) = eval_join_key(&step.key_pairs, KeySide::Probe, &tuple)?
        else {
            continue;
        };
        if keys.contains(&probe_key) {
            next_rows.push(tuple);
        }
    }
    Ok(clear_and_dedup_tuples(&step.clear_after, next_rows))
}

/// Build a deduplicated hash-bucket table over `right_table` in a single hash lookup per row (zero key clones).
fn build_join_hash_index<'a>(
    step: &CompiledJoinStep,
    right_table: &'a RelationTable,
    indexes: &ClauseIndexes<'a, '_>,
    budget: &mut JoinBudget,
) -> Result<FxHashMap<JoinKey, Vec<&'a CompareRow>>, CompareExecError> {
    let right_idx = usize::from(step.right_binding);
    let mut build_slots = Vec::with_capacity(right_idx + 1_usize);
    for _ in 0_usize..=right_idx {
        build_slots.push(BoundRow::Empty);
    }
    let mut raw_index: FxHashMap<JoinKey, (Vec<&'a CompareRow>, FxHashSet<&'a CompareRow>)> =
        FxHashMap::default();
    for row in &right_table.rows {
        if let Some(slot) = build_slots.get_mut(right_idx) {
            *slot = BoundRow::Row(row);
        }
        if all_preds_hold(&step.right_local_filters, &build_slots, indexes, budget)?
            == Flag::Lowered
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

/// Mutable scratch buffers and budget counters threaded across join-bucket probes.
struct JoinProbeState<'a, 'b> {
    /// Query-level probe and fanout budget.
    budget: &'b mut JoinBudget,
    /// Reusable probe-row buffer mutated in place for each candidate match.
    probe_slots: Vec<BoundRow<'a>>,
    /// Accumulated per-key fanout probe counts for multi-row buckets.
    per_key_probes: FxHashMap<JoinKey, usize>,
    /// Output surviving tuples for the current join step.
    next_rows: Vec<Vec<BoundRow<'a>>>,
}

/// Snapshot a materialized probe-slot slice into an owned tuple row.
#[inline]
fn snapshot_bound_row<'a>(slots: &[BoundRow<'a>]) -> Vec<BoundRow<'a>> {
    slots.to_vec()
}

/// Probe one matched hash bucket `matches` against `tuple`, appending surviving tuples into `state.next_rows`.
fn probe_join_bucket<'a>(
    step: &CompiledJoinStep,
    right_idx: usize,
    tuple: Vec<BoundRow<'a>>,
    probe_key: JoinKey,
    matches: &[&'a CompareRow],
    indexes: &ClauseIndexes<'a, '_>,
    state: &mut JoinProbeState<'a, '_>,
) -> Result<(), CompareExecError> {
    let multi_row_bucket = matches.len() > 1_usize;
    let mut probed_in_bucket = 0_usize;
    state.probe_slots.clear();
    state.probe_slots.extend_from_slice(&tuple);
    for &matched_row in matches {
        if multi_row_bucket {
            state.budget.record_probe()?;
            probed_in_bucket = probed_in_bucket.saturating_add(1_usize);
            let key_total = state
                .per_key_probes
                .get(&probe_key)
                .copied()
                .unwrap_or(0_usize)
                .saturating_add(probed_in_bucket);
            state.budget.check_key_fanout(key_total)?;
        } else {
            state.budget.record_key_probe();
        }
        if let Some(slot) = state.probe_slots.get_mut(right_idx) {
            *slot = BoundRow::Row(matched_row);
        }
        if all_preds_hold(
            &step.post_step_filters,
            &state.probe_slots,
            indexes,
            state.budget,
        )? == Flag::Raised
        {
            if step.mode == JoinStepMode::SemiJoin {
                state.next_rows.push(tuple);
                break;
            }
            state.next_rows.push(snapshot_bound_row(&state.probe_slots));
            if multi_row_bucket {
                state
                    .budget
                    .check_intermediate_rows(state.next_rows.len())?;
            }
        }
    }
    if multi_row_bucket && probed_in_bucket > 0_usize {
        let entry = state.per_key_probes.entry(probe_key).or_insert(0_usize);
        *entry = entry.saturating_add(probed_in_bucket);
        state.budget.check_key_fanout(*entry)?;
    }
    Ok(())
}

/// Execute one hash-indexed equi-join or deduplicated semi-join step over surviving row tuples.
fn execute_join_step<'a>(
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
    if step.mode == JoinStepMode::SemiJoin && step.post_step_filters.is_empty() {
        return execute_key_only_semi_join(step, right_table, current, indexes, budget);
    }
    let hash_index = build_join_hash_index(step, right_table, indexes, budget)?;
    if hash_index.is_empty() {
        return Ok(Vec::new());
    }
    let right_idx = usize::from(step.right_binding);
    let mut state = JoinProbeState {
        budget,
        probe_slots: Vec::new(),
        per_key_probes: FxHashMap::default(),
        next_rows: Vec::new(),
    };
    for tuple in current {
        let KeyOutcome::Ready(probe_key) = eval_join_key(&step.key_pairs, KeySide::Probe, &tuple)?
        else {
            continue;
        };
        let Some(matches) = hash_index.get(&probe_key) else {
            continue;
        };
        probe_join_bucket(
            step, right_idx, tuple, probe_key, matches, indexes, &mut state,
        )?;
    }
    Ok(clear_and_dedup_tuples(&step.clear_after, state.next_rows))
}

/// Evaluate one compiled emit field into a `(name, CompareCell)` payload pair.
fn project_emit_field(
    field: &CompiledEmitField,
    rows: &[BoundRow<'_>],
) -> Result<(Box<str>, CompareCell), CompareExecError> {
    let cell = match eval_expr(&field.expr, rows)? {
        EvalOutcome::Value(val) => val.into_compare_cell()?,
        EvalOutcome::Absent => CompareCell::Absent,
    };
    Ok((field.name.clone(), cell))
}

/// Project one surviving joined tuple into a `CompareHit` with strict anchor typing and explicit `Absent`.
fn project_hit(
    clause: &CompiledCompareClause,
    rows: &[BoundRow<'_>],
) -> Result<CompareHit, CompareExecError> {
    let (file, span) = match clause.anchor {
        CompareEmitAnchor::SpanColumn(col_ref) => {
            let Some(BoundRow::Row(row)) = rows.get(usize::from(col_ref.binding)) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            let Some(cell) = row.cells.get(usize::from(col_ref.column)) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            match cell {
                CompareCell::Span { file, start, end } => (
                    file.clone(),
                    HitSpan::Range(ByteSpan {
                        start: *start,
                        end: *end,
                    }),
                ),
                CompareCell::File(_)
                | CompareCell::Text(_)
                | CompareCell::Number(_)
                | CompareCell::Absent => return Err(CompareExecError::InvalidAnchorCell),
            }
        }
        CompareEmitAnchor::FileColumn(col_ref) => {
            let Some(BoundRow::Row(row)) = rows.get(usize::from(col_ref.binding)) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            let Some(cell) = row.cells.get(usize::from(col_ref.column)) else {
                return Err(CompareExecError::ColumnOutOfBounds);
            };
            match cell {
                CompareCell::File(file) | CompareCell::Text(file) => {
                    (file.clone(), HitSpan::FileOnly)
                }
                CompareCell::Span { .. } | CompareCell::Number(_) | CompareCell::Absent => {
                    return Err(CompareExecError::InvalidAnchorCell);
                }
            }
        }
    };
    let mut cells = Vec::with_capacity(clause.fields.len());
    for field in &clause.fields {
        cells.push(project_emit_field(field, rows)?);
    }
    Ok(CompareHit {
        rule: clause.rule,
        file,
        span,
        cells: cells.into_boxed_slice(),
    })
}

/// Probe all top-level hoisted subqueries for `tuple`, short-circuiting on the first failure.
fn all_top_subqueries_hold(
    top_subqueries: &[SubqueryId],
    tuple: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
    budget: &mut JoinBudget,
) -> Result<Flag, CompareExecError> {
    for &sub_id in top_subqueries {
        if probe_subquery(sub_id, tuple, indexes, budget)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Probe all top-level hoisted cycle checks for `tuple`, short-circuiting on the first failure.
fn all_top_cycles_hold(
    top_cycles: &[CycleId],
    tuple: &[BoundRow<'_>],
    indexes: &ClauseIndexes<'_, '_>,
) -> Result<Flag, CompareExecError> {
    for &cyc_id in top_cycles {
        if eval_cycle(cyc_id, tuple, indexes)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Execute one compiled Stage-2 clause, building ALL SCC and subquery indexes ONCE upfront.
fn execute_clause(
    clause: &CompiledCompareClause,
    ctx: &mut ExecCtx<'_>,
    out: &mut Vec<CompareHit>,
    subquery_builds: &mut usize,
) -> Result<JoinBudget, CompareExecError> {
    // 1. Exhaustive SCC preparation across ALL hoisted cycle specs in the clause (top-level & nested).
    for cycle in &clause.cycles {
        ctx.ensure_scc(
            cycle.edge_relation,
            usize::from(cycle.src_column),
            usize::from(cycle.dst_column),
        )?;
    }

    let mut budget = JoinBudget::default_budget();

    // 2. Build EVERY hoisted subquery index ONCE upfront in topological post-order.
    let mut built_subqueries: Vec<BuiltSubquery<'_>> = Vec::with_capacity(clause.subqueries.len());
    for spec in &clause.subqueries {
        let built = build_subquery(
            spec,
            ctx,
            &clause.subqueries,
            &built_subqueries,
            &clause.cycles,
            &mut budget,
        )?;
        *subquery_builds = subquery_builds.saturating_add(1_usize);
        built_subqueries.push(built);
    }

    let indexes = ClauseIndexes {
        ctx,
        subquery_specs: &clause.subqueries,
        subqueries: &built_subqueries,
        cycles: &clause.cycles,
    };

    // 3. Scan seed binding with local filters and deduplicate identical seed rows before joins.
    let binding_count = usize::from(clause.binding_count);
    let seed_idx = usize::from(clause.seed_binding);
    let seed_table = indexes.ctx.table(clause.seed_relation)?;
    let mut seen_seeds: FxHashSet<&CompareRow> = FxHashSet::default();
    let mut surviving: Vec<Vec<BoundRow<'_>>> = Vec::new();
    for row in &seed_table.rows {
        if !seen_seeds.insert(row) {
            continue;
        }
        if eval_local_filters(
            &clause.seed_local_filters,
            seed_idx,
            row,
            &indexes,
            &mut budget,
        )? == Flag::Lowered
        {
            continue;
        }
        let mut tuple = vec![BoundRow::Empty; binding_count];
        if let Some(slot) = tuple.get_mut(seed_idx) {
            *slot = BoundRow::Row(row);
        }
        surviving.push(tuple);
    }

    // 4. Execute connected equi-join / deduplicated semi-join steps.
    for step in &clause.join_steps {
        surviving = execute_join_step(step, surviving, &indexes, &mut budget)?;
        if surviving.is_empty() {
            return Ok(budget);
        }
    }

    // 5. Evaluate remaining residuals, top-level hoisted subqueries, and cycles; emit hits.
    for tuple in &surviving {
        if all_preds_hold(&clause.residual_predicates, tuple, &indexes, &mut budget)?
            == Flag::Lowered
        {
            continue;
        }
        if all_top_subqueries_hold(&clause.top_subqueries, tuple, &indexes, &mut budget)?
            == Flag::Lowered
        {
            continue;
        }
        if all_top_cycles_hold(&clause.top_cycles, tuple, &indexes)? == Flag::Raised {
            out.push(project_hit(clause, tuple)?);
        }
    }
    Ok(budget)
}

/// Execute all clauses in `program` against `tables` and return deterministically sorted & deduplicated hits.
pub(super) fn execute_program(
    program: &CompareProgram,
    tables: &[RelationTable],
) -> Result<Vec<CompareHit>, CompareExecError> {
    let mut ctx = ExecCtx::new(program, tables)?;
    let mut hits = Vec::new();
    let mut builds = 0_usize;
    for clause in &program.clauses {
        drop(execute_clause(clause, &mut ctx, &mut hits, &mut builds)?);
    }
    hits.sort_unstable();
    hits.dedup();
    Ok(hits)
}

/// Test-only execution entrypoint returning hits, upfront index build counts, and probe counters.
#[cfg(test)]
pub(crate) fn execute_program_with_stats(
    program: &CompareProgram,
    tables: &[RelationTable],
) -> Result<(Vec<CompareHit>, ExecStats), CompareExecError> {
    let mut ctx = ExecCtx::new(program, tables)?;
    let mut hits = Vec::new();
    let mut builds = 0_usize;
    let mut key_probes = 0_usize;
    let mut bucket_probes = 0_usize;
    for clause in &program.clauses {
        let budget = execute_clause(clause, &mut ctx, &mut hits, &mut builds)?;
        key_probes = key_probes.saturating_add(budget.key_probes());
        bucket_probes = bucket_probes.saturating_add(budget.bucket_probes());
    }
    hits.sort_unstable();
    hits.dedup();
    Ok((
        hits,
        ExecStats {
            subquery_builds: builds,
            key_probes,
            bucket_probes,
        },
    ))
}
