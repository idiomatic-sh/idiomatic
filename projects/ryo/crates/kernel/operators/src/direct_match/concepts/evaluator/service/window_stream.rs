//! File-preorder stream slot state machines and filtering helpers for `evaluator`.

use super::super::types::{EvalCtx, EvalInt, EvalReject, FactRow, OpEntry, Scalar};
use super::window::{CondSlotRange, StreamEnv, StreamKey, StreamSlotState};
use super::window_eval::{collect_child_counts_for, collect_ops_for, eval_row_inner};
use super::{condition, extent, row_eval, scalars, window};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{CompiledClause, CompiledCondition, FileContext, SourceBytes};
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::MatchValue;
use std::mem;

/// Construct an empty `StreamSlotState::PriorCount` entry.
#[inline]
fn make_prior_count_slot<'a>(
    inner: &'a MatchValue,
    expr_regexes: &'a [CompiledRegex],
    rx_offset: Count,
) -> StreamSlotState<'a> {
    StreamSlotState::PriorCount {
        inner,
        expr_regexes,
        rx_offset,
        seen: FxHashMap::default(),
    }
}

/// Count per-key occurrences of `inner` across all `rows` for `MatchValue::CountInFile`.
fn count_stream_totals<T>(
    tree: &T,
    inner: &MatchValue,
    expr_regexes: &[CompiledRegex],
    rx_offset: Count,
    rows: &[FactRow<T::Node>],
    env: StreamEnv<'_>,
) -> FxHashMap<StreamKey, EvalInt>
where
    T: SyntaxTreeServicePort,
{
    let mut totals: FxHashMap<StreamKey, EvalInt> = FxHashMap::default();
    let mut ops = Vec::new();
    for row in rows {
        if let Ok(val) = eval_row_inner(tree, inner, row, env, expr_regexes, rx_offset, &mut ops)
            && let Ok(key) = window::scalar_to_stream_key(val)
        {
            let entry = totals.entry(key).or_insert(EvalInt(0));
            entry.0 += 1;
        }
    }
    totals
}

/// Evaluate the first row's scalar value for `MatchValue::FirstInFile`.
fn eval_first_in_file<T>(
    tree: &T,
    inner: &MatchValue,
    expr_regexes: &[CompiledRegex],
    rx_offset: Count,
    rows: &[FactRow<T::Node>],
    env: StreamEnv<'_>,
) -> Result<Scalar<'static>, EvalReject>
where
    T: SyntaxTreeServicePort,
{
    let mut ops = Vec::new();
    match rows.first() {
        Some(first) => eval_row_inner(tree, inner, first, env, expr_regexes, rx_offset, &mut ops),
        None => Err(EvalReject::Undefined),
    }
}

/// Iteratively initialize per-slot file-stream state machines for all stream expressions in `expr`.
fn collect_stream_slots<'a, T>(
    tree: &T,
    expr: &'a MatchValue,
    expr_regexes: &'a [CompiledRegex],
    rx_cursor: &mut Count,
    rows: &[FactRow<T::Node>],
    env: StreamEnv<'_>,
    out: &mut Vec<StreamSlotState<'a>>,
) where
    T: SyntaxTreeServicePort,
{
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::FirstInFile(inner) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                let value = eval_first_in_file(tree, inner, expr_regexes, rx_offset, rows, env);
                out.push(StreamSlotState::First { value });
            }
            MatchValue::PrevInFile(inner) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                out.push(StreamSlotState::Prev {
                    inner,
                    expr_regexes,
                    rx_offset,
                    prev: Err(EvalReject::Undefined),
                });
            }
            MatchValue::PriorCountInFile(inner) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                out.push(make_prior_count_slot(inner, expr_regexes, rx_offset));
            }
            MatchValue::CountInFile(inner) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(inner).0;
                let totals = count_stream_totals(tree, inner, expr_regexes, rx_offset, rows, env);
                out.push(StreamSlotState::TotalCount {
                    inner,
                    expr_regexes,
                    rx_offset,
                    totals,
                });
            }
            MatchValue::CountMatches(inner, _) | MatchValue::DistinctMatches(inner, _) => {
                rx_cursor.0 += 1;
                stack.push(inner);
            }
            MatchValue::Tuple(items) => stack.extend(items.iter().rev()),
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner) => stack.push(inner),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
}

/// Advance one file-stream slot state machine for `row` and return its current value.
fn step_stream_slot<T>(
    tree: &T,
    slot: &mut StreamSlotState<'_>,
    row: &FactRow<T::Node>,
    env: StreamEnv<'_>,
    ops: &mut Vec<OpEntry>,
) -> Result<Scalar<'static>, EvalReject>
where
    T: SyntaxTreeServicePort,
{
    match slot {
        StreamSlotState::First { value } => value.clone(),
        StreamSlotState::Prev {
            inner,
            expr_regexes,
            rx_offset,
            prev,
        } => {
            let cur = eval_row_inner(tree, inner, row, env, expr_regexes, *rx_offset, ops);
            mem::replace(prev, cur)
        }
        StreamSlotState::PriorCount {
            inner,
            expr_regexes,
            rx_offset,
            seen,
        } => {
            let val = eval_row_inner(tree, inner, row, env, expr_regexes, *rx_offset, ops)?;
            let key = window::scalar_to_stream_key(val)?;
            let entry = seen.entry(key).or_insert(EvalInt(0));
            let prior = *entry;
            entry.0 += 1;
            Ok(Scalar::Number(prior))
        }
        StreamSlotState::TotalCount {
            inner,
            expr_regexes,
            rx_offset,
            totals,
        } => {
            let val = eval_row_inner(tree, inner, row, env, expr_regexes, *rx_offset, ops)?;
            let key = window::scalar_to_stream_key(val)?;
            let total = totals.get(&key).copied().unwrap_or(EvalInt(0));
            Ok(Scalar::Number(total))
        }
    }
}

/// Evaluate one stream-windowed condition against the current row's precomputed slot values.
fn eval_stream_cond<T>(
    tree: &T,
    cond: &CompiledCondition,
    range: CondSlotRange,
    row: &FactRow<T::Node>,
    env: StreamEnv<'_>,
    row_vals: &[Result<Scalar<'static>, EvalReject>],
    ops: &mut Vec<OpEntry>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    collect_ops_for(
        tree,
        &[&cond.condition.left, &cond.condition.right],
        &row.bindings,
        ops,
    );
    let mut child_counts = Vec::new();
    collect_child_counts_for(
        tree,
        &[&cond.condition.left, &cond.condition.right],
        &row.bindings,
        &mut child_counts,
    );
    let ctx = EvalCtx {
        bindings: &row.bindings,
        source: env.src,
        file: env.file,
        line_starts: env.starts,
        facts: &row.facts,
        ops,
        anc_counts: &row.anc_counts,
        anc_count_queries: env.anc_count_queries,
        child_counts: &child_counts,
        window: Err(EvalReject::Undefined),
    };
    let slice = row_vals.get(range.start.0..range.end.0).unwrap_or(&[]);
    row_eval::eval_result_to_flag(condition::eval_cond_with_windows(cond, &ctx, slice))
}

/// Registered file-stream slot state machines and their per-condition ranges for one clause.
struct CompiledStreamSlots<'a> {
    /// Ordered slot state machines stepped once per row.
    slots: Vec<StreamSlotState<'a>>,
    /// Top-level stream conditions paired with their slot range.
    cond_ranges: Vec<(&'a CompiledCondition, CondSlotRange)>,
    /// Stream `or` groups paired with per-branch condition slot ranges.
    og_ranges: Vec<Vec<Vec<(&'a CompiledCondition, CondSlotRange)>>>,
}

/// Register stream slots for one condition's left and right sides and return their slot range.
fn register_cond_stream_slots<'a, T>(
    tree: &T,
    cond: &'a CompiledCondition,
    rows: &[FactRow<T::Node>],
    env: StreamEnv<'_>,
    slots: &mut Vec<StreamSlotState<'a>>,
) -> CondSlotRange
where
    T: SyntaxTreeServicePort,
{
    let start = Count(slots.len());
    let mut rx_cursor = Count(0);
    collect_stream_slots(
        tree,
        &cond.condition.left,
        &cond.expr_regexes,
        &mut rx_cursor,
        rows,
        env,
        slots,
    );
    collect_stream_slots(
        tree,
        &cond.condition.right,
        &cond.expr_regexes,
        &mut rx_cursor,
        rows,
        env,
        slots,
    );
    CondSlotRange {
        start,
        end: Count(slots.len()),
    }
}

/// Register stream slots for all conditions in one `or` branch.
fn build_branch_stream_slots<'a, T>(
    tree: &T,
    branch: &'a [CompiledCondition],
    rows: &[FactRow<T::Node>],
    env: StreamEnv<'_>,
    slots: &mut Vec<StreamSlotState<'a>>,
) -> Vec<(&'a CompiledCondition, CondSlotRange)>
where
    T: SyntaxTreeServicePort,
{
    let mut cond_list = Vec::with_capacity(branch.len());
    for cond in branch {
        let range = register_cond_stream_slots(tree, cond, rows, env, slots);
        cond_list.push((cond, range));
    }
    cond_list
}

/// Register stream slots for all branches in one stream `or` group.
fn build_or_group_stream_slots<'a, T>(
    tree: &T,
    branches: &'a [Box<[CompiledCondition]>],
    rows: &[FactRow<T::Node>],
    env: StreamEnv<'_>,
    slots: &mut Vec<StreamSlotState<'a>>,
) -> Vec<Vec<(&'a CompiledCondition, CondSlotRange)>>
where
    T: SyntaxTreeServicePort,
{
    let mut branch_list = Vec::with_capacity(branches.len());
    for branch in branches {
        branch_list.push(build_branch_stream_slots(tree, branch, rows, env, slots));
    }
    branch_list
}

/// Build all file-stream slot state machines and condition ranges for `clause`.
fn build_stream_slots<'a, T>(
    tree: &T,
    clause: &'a CompiledClause,
    rows: &[FactRow<T::Node>],
    env: StreamEnv<'_>,
) -> CompiledStreamSlots<'a>
where
    T: SyntaxTreeServicePort,
{
    let mut slots: Vec<StreamSlotState<'a>> = Vec::new();
    let mut cond_ranges = Vec::new();
    for cond in &clause.conditions {
        if window::cond_has_file_stream(cond) == Flag::Raised
            && window::cond_has_group_win(cond) == Flag::Lowered
        {
            let range = register_cond_stream_slots(tree, cond, rows, env, &mut slots);
            cond_ranges.push((cond, range));
        }
    }
    let mut og_ranges = Vec::new();
    for group in &clause.or_groups {
        if window::or_group_has_file_stream(group) == Flag::Lowered {
            continue;
        }
        og_ranges.push(build_or_group_stream_slots(
            tree, &group.0, rows, env, &mut slots,
        ));
    }
    CompiledStreamSlots {
        slots,
        cond_ranges,
        og_ranges,
    }
}

/// Advance all stream slot state machines once for `row`, storing results in `row_vals`.
fn step_all_stream_slots<T>(
    tree: &T,
    slots: &mut [StreamSlotState<'_>],
    row: &FactRow<T::Node>,
    env: StreamEnv<'_>,
    ops: &mut Vec<OpEntry>,
    row_vals: &mut Vec<Result<Scalar<'static>, EvalReject>>,
) where
    T: SyntaxTreeServicePort,
{
    row_vals.clear();
    for slot in slots {
        row_vals.push(step_stream_slot(tree, slot, row, env, ops));
    }
}

/// Return whether every condition in a stream slice holds for `row`.
fn stream_conds_hold<T>(
    tree: &T,
    conds: &[(&CompiledCondition, CondSlotRange)],
    row: &FactRow<T::Node>,
    env: StreamEnv<'_>,
    row_vals: &[Result<Scalar<'static>, EvalReject>],
    ops: &mut Vec<OpEntry>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    for &(cond, range) in conds {
        if eval_stream_cond(tree, cond, range, row, env, row_vals, ops)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Return whether at least one branch in a stream `or` group holds for `row`.
fn stream_or_group_holds<T>(
    tree: &T,
    group: &[Vec<(&CompiledCondition, CondSlotRange)>],
    row: &FactRow<T::Node>,
    env: StreamEnv<'_>,
    row_vals: &[Result<Scalar<'static>, EvalReject>],
    ops: &mut Vec<OpEntry>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    for branch in group {
        if stream_conds_hold(tree, branch, row, env, row_vals, ops)? == Flag::Raised {
            return Ok(Flag::Raised);
        }
    }
    Ok(Flag::Lowered)
}

/// Return whether all top-level stream conditions and stream `or` groups hold for `row`.
fn row_passes_stream_filters<T>(
    tree: &T,
    compiled: &CompiledStreamSlots<'_>,
    row: &FactRow<T::Node>,
    env: StreamEnv<'_>,
    row_vals: &[Result<Scalar<'static>, EvalReject>],
    ops: &mut Vec<OpEntry>,
) -> Result<Flag, WalkError>
where
    T: SyntaxTreeServicePort,
{
    if stream_conds_hold(tree, &compiled.cond_ranges, row, env, row_vals, ops)? == Flag::Lowered {
        return Ok(Flag::Lowered);
    }
    for group in &compiled.og_ranges {
        if stream_or_group_holds(tree, group, row, env, row_vals, ops)? == Flag::Lowered {
            return Ok(Flag::Lowered);
        }
    }
    Ok(Flag::Raised)
}

/// Sort `rows` in file preorder and filter them through all file-stream conditions and `or` groups.
pub(super) fn filter_file_stream_rows<T>(
    tree: &T,
    clause: &CompiledClause,
    mut rows: Vec<FactRow<T::Node>>,
    file: FileContext<'_>,
    src: SourceBytes<'_>,
    line_starts: &mut Vec<Count>,
) -> Result<Vec<FactRow<T::Node>>, WalkError>
where
    T: SyntaxTreeServicePort,
{
    if rows.is_empty() {
        return Ok(rows);
    }
    if !rows.is_sorted_by_key(window::row_preorder_key) {
        let mut indexed: Vec<(usize, FactRow<T::Node>)> = rows.into_iter().enumerate().collect();
        indexed.sort_unstable_by_key(|(idx, row)| (window::row_preorder_key(row), *idx));
        rows = indexed.into_iter().map(|(_, row)| row).collect();
    }
    let cond_needs_lines = |cond: &CompiledCondition| {
        condition::needs_line_index(&cond.condition.left) == Flag::Raised
            || condition::needs_line_index(&cond.condition.right) == Flag::Raised
    };
    let need_lines =
        clause.conditions.iter().any(|cond| {
            window::cond_has_file_stream(cond) == Flag::Raised && cond_needs_lines(cond)
        }) || clause
            .or_groups
            .iter()
            .filter(|group| window::or_group_has_file_stream(group) == Flag::Raised)
            .flat_map(|group| group.0.iter())
            .flat_map(|branch| branch.iter())
            .any(cond_needs_lines);
    let starts = if need_lines {
        extent::ensure_lines(src, line_starts)
    } else {
        &[][..]
    };
    let env = StreamEnv {
        file,
        src,
        starts,
        anc_count_queries: &clause.anc_count_queries,
    };
    let mut compiled = build_stream_slots(tree, clause, &rows, env);
    let mut kept = Vec::with_capacity(rows.len());
    let mut row_vals: Vec<Result<Scalar<'static>, EvalReject>> =
        Vec::with_capacity(compiled.slots.len());
    let mut ops = Vec::new();
    for row in rows {
        step_all_stream_slots(
            tree,
            &mut compiled.slots,
            &row,
            env,
            &mut ops,
            &mut row_vals,
        );
        if row_passes_stream_filters(tree, &compiled, &row, env, &row_vals, &mut ops)?
            == Flag::Raised
        {
            kept.push(row);
        }
    }
    Ok(kept)
}
