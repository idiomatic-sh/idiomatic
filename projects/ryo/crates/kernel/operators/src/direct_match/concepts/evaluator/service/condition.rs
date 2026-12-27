//! Pure condition metadata queries and top-level scalar/condition evaluation entrypoints.

use super::super::types::{EvalCtx, EvalReject, WinScalar};
use super::condition_eval;
pub(super) use super::condition_eval::CondEvalScratch;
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

/// Return `Flag::Raised` when `expr` is a leaf `MatchValue` without nested subexpressions.
#[inline]
const fn is_non_window_leaf(expr: &MatchValue) -> Flag {
    if matches!(
        expr,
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
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether `expr` contains any group-window or file-stream aggregate expression (zero-alloc on leaves).
pub(super) fn has_window_expr(expr: &MatchValue) -> Flag {
    if is_non_window_leaf(expr) == Flag::Raised {
        return Flag::Lowered;
    }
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

/// Return whether evaluating `expr` requires the physical line-start offset index (zero-alloc on leaves).
pub(super) fn needs_line_index(expr: &MatchValue) -> Flag {
    if let MatchValue::Read(
        _,
        MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column
        | MatchProperty::FileLines,
    ) = expr
    {
        return Flag::Raised;
    }
    if is_non_window_leaf(expr) == Flag::Raised {
        return Flag::Lowered;
    }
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

/// Collect unique capture slots whose `MatchProperty::Op` token span is read by `expr` (zero-alloc on leaves).
pub(super) fn collect_op_slots(expr: &MatchValue, out: &mut Vec<Count>) {
    if let MatchValue::Read(slot, MatchProperty::Op) = expr {
        if !out.contains(slot) {
            out.push(*slot);
        }
        return;
    }
    if is_non_window_leaf(expr) == Flag::Raised {
        return;
    }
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

/// Evaluate `cond` against `ctx` without precomputed scalar window values, reusing `scratch`.
pub(super) fn eval_cond<'a, N>(
    cond: &'a CompiledCondition,
    ctx: &EvalCtx<'_, N>,
    scratch: &mut CondEvalScratch<'a>,
) -> Result<(), EvalReject>
where
    N: Copy,
{
    eval_cond_with_windows(cond, ctx, &[], scratch)
}

/// Evaluate `cond` against `ctx` using precomputed scalar `win_vals` and reusable `scratch`.
pub(super) fn eval_cond_with_windows<'a, N>(
    cond: &'a CompiledCondition,
    ctx: &EvalCtx<'_, N>,
    win_vals: &[Result<WinScalar, EvalReject>],
    scratch: &mut CondEvalScratch<'a>,
) -> Result<(), EvalReject>
where
    N: Copy,
{
    condition_eval::eval_cond_with_windows(cond, ctx, win_vals, scratch)
}

/// Evaluate `expr` to a shared owned `WinScalar` for stream and extraction consumers, reusing `scratch`.
pub(super) fn eval_scalar_owned<'a, N>(
    expr: &'a MatchValue,
    ctx: &EvalCtx<'_, N>,
    expr_regexes: &[CompiledRegex],
    rx_idx: &mut Count,
    scratch: &mut CondEvalScratch<'a>,
) -> Result<WinScalar, EvalReject>
where
    N: Copy,
{
    condition_eval::eval_scalar_owned(expr, ctx, expr_regexes, rx_idx, scratch)
}

/// Evaluate one pre-parse file-only condition against `ctx`.
pub(super) fn eval_file_cond(
    cond: &CompiledCondition,
    ctx: &EvalCtx<'_, ()>,
) -> Result<(), EvalReject> {
    let mut scratch = CondEvalScratch::new();
    eval_cond(cond, ctx, &mut scratch)
}
