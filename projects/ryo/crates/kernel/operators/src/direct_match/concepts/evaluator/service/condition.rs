//! Pure condition metadata queries and top-level scalar/condition evaluation entrypoints.

use super::super::types::{EvalCtx, EvalReject, WinScalar};
use super::condition_eval;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::CompiledCondition;
use rustc_hash::FxHashSet;
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchProperty, MatchValue, Series};

/// Return whether `prop` produces a collection of syntax items that expands candidate rows.
#[inline]
pub(super) const fn is_collection_prop(prop: SyntaxProperty) -> Flag {
    if matches!(
        prop,
        SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether `expr` contains any group-window or file-stream aggregate expression.
pub(super) fn has_window_expr(expr: &MatchValue) -> Flag {
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => return Flag::Raised,
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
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
            | MatchValue::ChildCount(..) => {}
        }
    }
    Flag::Lowered
}

/// Return whether evaluating `expr` requires the physical line-start offset index.
pub(super) fn needs_line_index(expr: &MatchValue) -> Flag {
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(
                _,
                MatchProperty::Line
                | MatchProperty::EndLine
                | MatchProperty::Column
                | MatchProperty::FileLines,
            ) => return Flag::Raised,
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
            MatchValue::Tuple(items) => stack.extend(items.iter()),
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
    Flag::Lowered
}

/// Collect unique capture slots whose `MatchProperty::Op` token span is read by `expr`.
pub(super) fn collect_op_slots(expr: &MatchValue, out: &mut Vec<Count>) {
    let mut seen: FxHashSet<Count> = FxHashSet::default();
    seen.extend(out.iter().copied());
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(slot, MatchProperty::Op) => {
                if seen.insert(*slot) {
                    out.push(*slot);
                }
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
            | MatchValue::ChildCount(..)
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

/// Evaluate `cond` against `ctx` without precomputed scalar window values.
pub(super) fn eval_cond<N>(cond: &CompiledCondition, ctx: &EvalCtx<'_, N>) -> Result<(), EvalReject>
where
    N: Copy,
{
    eval_cond_with_windows(cond, ctx, &[])
}

/// Evaluate `cond` against `ctx` using precomputed scalar `win_vals`.
pub(super) fn eval_cond_with_windows<N>(
    cond: &CompiledCondition,
    ctx: &EvalCtx<'_, N>,
    win_vals: &[Result<WinScalar, EvalReject>],
) -> Result<(), EvalReject>
where
    N: Copy,
{
    condition_eval::eval_cond_with_windows(cond, ctx, win_vals)
}

/// Evaluate `expr` to a shared owned `WinScalar` for stream and extraction consumers.
pub(super) fn eval_scalar_owned<N>(
    expr: &MatchValue,
    ctx: &EvalCtx<'_, N>,
    expr_regexes: &[CompiledRegex],
    rx_idx: &mut Count,
) -> Result<WinScalar, EvalReject>
where
    N: Copy,
{
    condition_eval::eval_scalar_owned(expr, ctx, expr_regexes, rx_idx)
}

/// Evaluate one pre-parse file-only condition against `ctx`.
pub(super) fn eval_file_cond(
    cond: &CompiledCondition,
    ctx: &EvalCtx<'_, ()>,
) -> Result<(), EvalReject> {
    eval_cond(cond, ctx)
}
