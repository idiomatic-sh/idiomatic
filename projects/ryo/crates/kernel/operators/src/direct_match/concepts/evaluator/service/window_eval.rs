//! Tree-backed child-count and group-window evaluation helpers.

use super::super::types::{EvalCtx, EvalInt, EvalReject, FactRow, OpEntry, Scalar, WindowValue};
use super::window::{GroupWinResult, StreamEnv};
use super::{condition, extent, row_eval, scalars, window};
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::internal::DirectBoundNode;
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, FileContext, SourceBytes,
};
use rustc_hash::FxHashSet;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{MatchValue, Series};

/// Count children of `slot`'s bound node matching `kinds` and append the count to `out`.
fn push_child_count<T>(
    tree: &T,
    slot: Count,
    kinds: &[ryo_language::KindBits],
    bindings: &[BoundSlot<T::Node>],
    children: &mut Vec<T::Node>,
    out: &mut Vec<EvalInt>,
) where
    T: SyntaxTreeServicePort,
{
    let count = match row_eval::find_bound(bindings, slot) {
        row_eval::BoundLookup::Found(bound) => match bound.node {
            DirectBoundNode::Node(node) => {
                children.clear();
                tree.children(node, children);
                children
                    .iter()
                    .filter(|&&child| kinds.contains(&tree.node(child).kind))
                    .count()
            }
            DirectBoundNode::Token { .. } | DirectBoundNode::Leaf => 0,
        },
        row_eval::BoundLookup::Absent => 0,
    };
    out.push(EvalInt(i64::try_from(count).unwrap_or(i64::MAX)));
}

/// Iteratively collect `ChildCount` values for `expr` in expression traversal order.
fn collect_child_counts_expr<T>(
    tree: &T,
    expr: &MatchValue,
    bindings: &[BoundSlot<T::Node>],
    children: &mut Vec<T::Node>,
    out: &mut Vec<EvalInt>,
) where
    T: SyntaxTreeServicePort,
{
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::ChildCount(slot, kinds) => {
                push_child_count(tree, *slot, kinds, bindings, children, out);
            }
            MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner))
            | MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter().rev()),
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
            | MatchValue::Maximum(
                Series::Start(_)
                | Series::Column(..)
                | Series::Difference(..)
                | Series::PriorMax(..),
            )
            | MatchValue::DistinctCount(
                Series::Start(_)
                | Series::Column(..)
                | Series::Difference(..)
                | Series::PriorMax(..),
            ) => {}
        }
    }
}

/// Populate `out` with all `ChildCount` subexpression values across `exprs`.
pub(super) fn collect_child_counts_for<T>(
    tree: &T,
    exprs: &[&MatchValue],
    bindings: &[BoundSlot<T::Node>],
    out: &mut Vec<EvalInt>,
) where
    T: SyntaxTreeServicePort,
{
    out.clear();
    if exprs
        .iter()
        .all(|expr| scalars::count_child_counts(expr).0 == 0)
    {
        return;
    }
    let mut children = Vec::new();
    for expr in exprs {
        collect_child_counts_expr(tree, expr, bindings, &mut children, out);
    }
}

/// Populate `out` with operator token spans required by `MatchProperty::Op` reads in `exprs`.
pub(super) fn collect_ops_for<T>(
    tree: &T,
    exprs: &[&MatchValue],
    bindings: &[BoundSlot<T::Node>],
    out: &mut Vec<OpEntry>,
) where
    T: SyntaxTreeServicePort,
{
    out.clear();
    let mut slots = Vec::new();
    for expr in exprs {
        condition::collect_op_slots(expr, &mut slots);
    }
    for slot in slots {
        if let row_eval::BoundLookup::Found(bound) = row_eval::find_bound(bindings, slot)
            && let DirectBoundNode::Node(node) = bound.node
            && let NodeOperator::Present { span, .. } = tree.operator(node)
        {
            out.push(OpEntry { slot, span });
        }
    }
}

/// Evaluate one inner stream or window expression on `row` into an owned scalar.
pub(super) fn eval_row_inner<T>(
    tree: &T,
    expr: &MatchValue,
    row: &FactRow<T::Node>,
    env: StreamEnv<'_>,
    expr_regexes: &[CompiledRegex],
    rx_offset: Count,
    ops: &mut Vec<OpEntry>,
) -> Result<Scalar<'static>, EvalReject>
where
    T: SyntaxTreeServicePort,
{
    collect_ops_for(tree, &[expr], &row.bindings, ops);
    let mut child_counts = Vec::new();
    collect_child_counts_for(tree, &[expr], &row.bindings, &mut child_counts);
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
    let mut rx_cursor = rx_offset;
    condition::eval_scalar_owned(expr, &ctx, expr_regexes, &mut rx_cursor)
}

/// Evaluate a group-window `Series` across all `rows` into owned scalar values.
fn eval_series_scalar<T>(
    tree: &T,
    series: &Series,
    rows: &[FactRow<T::Node>],
    env: StreamEnv<'_>,
    expr_regexes: &[CompiledRegex],
    rx_offset: Count,
) -> Result<Vec<Scalar<'static>>, EvalReject>
where
    T: SyntaxTreeServicePort,
{
    match series {
        Series::Value(expr) => {
            let mut ops = Vec::new();
            let mut out = Vec::with_capacity(rows.len());
            for row in rows {
                out.push(eval_row_inner(
                    tree,
                    expr,
                    row,
                    env,
                    expr_regexes,
                    rx_offset,
                    &mut ops,
                )?);
            }
            Ok(out)
        }
        Series::Start(_) | Series::Column(..) | Series::Difference(..) | Series::PriorMax(..) => {
            Ok(window::eval_series(series, rows)?
                .into_iter()
                .map(Scalar::Number)
                .collect())
        }
    }
}

/// Count distinct scalar values in `vals` for `MatchValue::DistinctCount`.
fn distinct_scalar_count(vals: Vec<Scalar<'static>>) -> Result<Scalar<'static>, EvalReject> {
    let mut set = FxHashSet::default();
    for item in vals {
        set.extend([window::scalar_to_stream_key(item)?]);
    }
    let Ok(num) = i64::try_from(set.len()) else {
        return Err(EvalReject::Undefined);
    };
    Ok(Scalar::Number(EvalInt(num)))
}

/// Iteratively collect evaluated group-window scalar aggregates for `expr` in traversal order.
fn collect_group_win_scalars<T>(
    tree: &T,
    expr: &MatchValue,
    rows: &[FactRow<T::Node>],
    env: StreamEnv<'_>,
    expr_regexes: &[CompiledRegex],
    rx_cursor: &mut Count,
    out: &mut Vec<Result<Scalar<'static>, EvalReject>>,
) where
    T: SyntaxTreeServicePort,
{
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Maximum(series) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(cur).0;
                let val = eval_series_scalar(tree, series, rows, env, expr_regexes, rx_offset)
                    .and_then(|vals| vals.into_iter().max().ok_or(EvalReject::Undefined));
                out.push(val);
            }
            MatchValue::DistinctCount(series) => {
                let rx_offset = *rx_cursor;
                rx_cursor.0 += scalars::count_expr_regexes(cur).0;
                let val = eval_series_scalar(tree, series, rows, env, expr_regexes, rx_offset)
                    .and_then(distinct_scalar_count);
                out.push(val);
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
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => {}
        }
    }
}

/// Evaluate general scalar group-window aggregates for both sides of `cond`.
fn build_group_win_scalars<'a, T>(
    tree: &T,
    cond: &'a CompiledCondition,
    rows: &[FactRow<T::Node>],
    env: StreamEnv<'_>,
) -> GroupWinResult<'a>
where
    T: SyntaxTreeServicePort,
{
    let mut values = Vec::new();
    let mut rx_cursor = Count(0);
    collect_group_win_scalars(
        tree,
        &cond.condition.left,
        rows,
        env,
        &cond.expr_regexes,
        &mut rx_cursor,
        &mut values,
    );
    collect_group_win_scalars(
        tree,
        &cond.condition.right,
        rows,
        env,
        &cond.expr_regexes,
        &mut rx_cursor,
        &mut values,
    );
    GroupWinResult::Scalars { cond, values }
}

/// Precompute all group-window aggregates for `clause` across one grouped set of `rows`.
pub(super) fn compute_group_wins<'a, T>(
    tree: &T,
    clause: &'a CompiledClause,
    rows: &[FactRow<T::Node>],
    file: FileContext<'_>,
    src: SourceBytes<'_>,
    line_starts: &mut Vec<Count>,
) -> Vec<GroupWinResult<'a>>
where
    T: SyntaxTreeServicePort,
{
    let need_lines = clause.conditions.iter().any(|cond| {
        window::cond_has_group_win(cond) == Flag::Raised
            && (condition::needs_line_index(&cond.condition.left) == Flag::Raised
                || condition::needs_line_index(&cond.condition.right) == Flag::Raised)
    });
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
    let mut out = Vec::new();
    for cond in &clause.conditions {
        let left_win = window::has_group_window_expr(&cond.condition.left) == Flag::Raised;
        let right_win = window::has_group_window_expr(&cond.condition.right) == Flag::Raised;
        if !left_win && !right_win {
            continue;
        }
        if left_win
            && !right_win
            && window::is_classic_int_window(&cond.condition.left) == Flag::Raised
        {
            out.push(GroupWinResult::Int(WindowValue {
                cond,
                value: window::eval_win(&cond.condition.left, rows),
            }));
        } else if right_win
            && !left_win
            && window::is_classic_int_window(&cond.condition.right) == Flag::Raised
        {
            out.push(GroupWinResult::Int(WindowValue {
                cond,
                value: window::eval_win(&cond.condition.right, rows),
            }));
        } else {
            out.push(build_group_win_scalars(tree, cond, rows, env));
        }
    }
    out
}
