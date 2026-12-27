//! Scalar expression evaluation, property reading, and comparison operators for `evaluator`.

use super::super::types::{
    AffixSide, ArithOp, EvalBytes, EvalCtx, EvalFloatKey, EvalInt, EvalReject, Scalar, TupleBuf,
};
use super::scalars;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::internal::{CompiledTupleSet, ConditionRegex, FactBytes};
use crate::direct_match::schema::{BoundSlot, CompiledCondition, SourceBytes};
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, ExpressionKey, FloatPrecision, SyntaxValue,
};
use ryo_language::{Count, Flag, NameText, Offset};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue};
use std::borrow::Cow;
use std::cmp::Ordering;

/// Mutable traversal cursors threaded through scalar expression evaluation.
struct EvalCursors<'a> {
    /// Compiled inline regexes referenced by `CountMatches`/`DistinctMatches`.
    expr_regexes: &'a [CompiledRegex],
    /// Current index into `expr_regexes`.
    rx_idx: Count,
    /// Precomputed window aggregate values when evaluating a windowed condition.
    win_vals: &'a [Result<Scalar<'static>, EvalReject>],
    /// Current index into `win_vals`.
    win_idx: Count,
    /// Current index into `EvalCtx::child_counts`.
    cc_idx: Count,
}

/// Convert a `usize` count into a signed 64-bit integer or reject as `Undefined`.
#[inline]
fn usize_to_i64(count: usize) -> Result<i64, EvalReject> {
    let Ok(num) = i64::try_from(count) else {
        return Err(EvalReject::Undefined);
    };
    Ok(num)
}

/// Slice `src` by `[start..end]`, rejecting out-of-bounds spans as `Undefined`.
#[inline]
fn slice_bytes(
    src: SourceBytes<'_>,
    start: Offset,
    end: Offset,
) -> Result<SourceBytes<'_>, EvalReject> {
    let Ok(lo) = usize::try_from(start.0) else {
        return Err(EvalReject::Undefined);
    };
    let Ok(hi) = usize::try_from(end.0) else {
        return Err(EvalReject::Undefined);
    };
    src.0
        .get(lo..hi)
        .map(SourceBytes)
        .ok_or(EvalReject::Undefined)
}

/// Apply an ordering comparison operator to a computed `Ordering`.
#[inline]
const fn apply_ord(op: Comparison, ord: Ordering) -> Flag {
    let matched = match op {
        Comparison::Equal => matches!(ord, Ordering::Equal),
        Comparison::Unequal => !matches!(ord, Ordering::Equal),
        Comparison::Less => matches!(ord, Ordering::Less),
        Comparison::Greater => matches!(ord, Ordering::Greater),
        Comparison::AtMost => !matches!(ord, Ordering::Greater),
        Comparison::AtLeast => !matches!(ord, Ordering::Less),
        Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob => false,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Borrow the byte representation of a text-like `SyntaxValue`, if present.
#[inline]
fn syntax_value_bytes(val: &SyntaxValue) -> FactBytes<'_> {
    match val {
        SyntaxValue::BindingState(state) => FactBytes::Bytes(NameText::from(*state).0.as_bytes()),
        SyntaxValue::BindingAccess(access) => {
            FactBytes::Bytes(NameText::from(*access).0.as_bytes())
        }
        SyntaxValue::PatternStatus(status) => {
            FactBytes::Bytes(NameText::from(*status).0.as_bytes())
        }
        SyntaxValue::Text(text) => FactBytes::Bytes(text.as_bytes()),
        SyntaxValue::Absent
        | SyntaxValue::Number(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => FactBytes::Absent,
    }
}

/// Compare two `ExpressionKey`s, treating structurally compatible keys as equal.
#[inline]
fn compare_expr_keys(lhs: &ExpressionKey, rhs: &ExpressionKey) -> Ordering {
    if Compatibility::from((lhs, rhs)) == Compatibility::Compatible {
        Ordering::Equal
    } else {
        lhs.cmp(rhs)
    }
}

/// Count non-overlapping matches of `regex` in `haystack`.
#[inline]
fn regex_count_matches(regex: &CompiledRegex, haystack: SourceBytes<'_>) -> Count {
    let total = match regex {
        CompiledRegex::Full(data) => data.regex.find_slices(haystack.0).count(),
        CompiledRegex::StartsWith(_)
        | CompiledRegex::EndsWith(_)
        | CompiledRegex::ExactOneOf(_)
        | CompiledRegex::SingleByteClass(_)
        | CompiledRegex::PrefixAsciiClass(_)
        | CompiledRegex::AnyAsciiOrWords(_)
        | CompiledRegex::StartsWithOneOf(_) => {
            usize::from(scalars::regex_is_match(regex, haystack) == Flag::Raised)
        }
    };
    Count(total)
}

/// Evaluate `cond` against `ctx` using precomputed scalar `win_vals`.
pub(super) fn eval_cond_with_windows<N>(
    cond: &CompiledCondition,
    ctx: &EvalCtx<'_, N>,
    win_vals: &[Result<Scalar<'static>, EvalReject>],
) -> Result<(), EvalReject>
where
    N: Copy,
{
    let mut cursors = EvalCursors {
        expr_regexes: &cond.expr_regexes,
        rx_idx: Count(0),
        win_vals,
        win_idx: Count(0),
        cc_idx: Count(0),
    };
    let lhs = eval_val(&cond.condition.left, ctx, &mut cursors)?;
    let rhs = eval_val(&cond.condition.right, ctx, &mut cursors)?;
    compare_scalars(cond, lhs, rhs)
}

/// Evaluate `expr` to an owned `Scalar<'static>` for stream and extraction consumers.
pub(super) fn eval_scalar_owned<N>(
    expr: &MatchValue,
    ctx: &EvalCtx<'_, N>,
    expr_regexes: &[CompiledRegex],
    rx_idx: &mut Count,
) -> Result<Scalar<'static>, EvalReject>
where
    N: Copy,
{
    let mut cursors = EvalCursors {
        expr_regexes,
        rx_idx: *rx_idx,
        win_vals: &[],
        win_idx: Count(0),
        cc_idx: Count(0),
    };
    let result = eval_val(expr, ctx, &mut cursors);
    *rx_idx = cursors.rx_idx;
    match result? {
        Scalar::Number(num) => Ok(Scalar::Number(num)),
        Scalar::Bytes(bytes) => Ok(Scalar::Bytes(EvalBytes(Cow::Owned(bytes.0.into_owned())))),
        Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
    }
}

/// Evaluate a file-level or slot-bound `MatchValue::Read` expression.
fn eval_read_val<'a, N>(
    slot: Count,
    prop: MatchProperty,
    ctx: &EvalCtx<'a, N>,
) -> Result<Scalar<'a>, EvalReject>
where
    N: Copy,
{
    match prop {
        MatchProperty::File => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
            ctx.file.path.0.as_bytes(),
        )))),
        MatchProperty::FileExecutable => Ok(Scalar::Number(EvalInt(i64::from(
            ctx.file.executable == Flag::Raised,
        )))),
        MatchProperty::FileModule => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
            ctx.file.module.0.as_bytes(),
        )))),
        MatchProperty::FileReadable => Ok(Scalar::Number(EvalInt(i64::from(
            ctx.file.readable == Flag::Raised,
        )))),
        MatchProperty::FileLines => {
            let count = super::extent::logical_line_count_from_starts(ctx.source, ctx.line_starts);
            Ok(Scalar::Number(EvalInt(usize_to_i64(count)?)))
        }
        MatchProperty::Text
        | MatchProperty::Op
        | MatchProperty::FieldIndex
        | MatchProperty::Start
        | MatchProperty::End
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column
        | MatchProperty::Fact(_) => {
            let bound = ctx
                .bindings
                .iter()
                .find(|entry| entry.slot == slot)
                .copied()
                .ok_or(EvalReject::Undefined)?;
            eval_prop(bound, prop, ctx)
        }
    }
}

/// Resolve a precomputed window or file-stream expression from `ctx` or `cursors.win_vals`.
fn eval_window_val<'a, N>(
    expr: &'a MatchValue,
    ctx: &EvalCtx<'a, N>,
    cursors: &mut EvalCursors<'a>,
) -> Result<Scalar<'a>, EvalReject> {
    cursors.rx_idx.0 += scalars::count_expr_regexes(expr).0;
    cursors.cc_idx.0 += scalars::count_child_counts(expr).0;
    if cursors.win_vals.is_empty() {
        Ok(Scalar::Number(ctx.window?))
    } else {
        let idx = cursors.win_idx.0;
        cursors.win_idx.0 += 1;
        match cursors.win_vals.get(idx).ok_or(EvalReject::Undefined)? {
            Ok(Scalar::Number(num)) => Ok(Scalar::Number(*num)),
            Ok(Scalar::Bytes(bytes)) => {
                Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(bytes.0.as_ref()))))
            }
            Ok(Scalar::Float(key, prec)) => Ok(Scalar::Float(*key, prec)),
            Ok(Scalar::Expression(expr_key)) => Ok(Scalar::Expression(expr_key)),
            Err(err) => Err(*err),
        }
    }
}

/// Post-order stack frame for iterative compound `MatchValue` evaluation (zero recursion).
enum EvalFrame<'a> {
    /// Evaluate `expr` and push its resulting scalar onto the value stack.
    Eval(&'a MatchValue),
    /// Lowercase the top byte scalar.
    Lower,
    /// Compute natural-sort key of the top byte scalar.
    NaturalKey,
    /// Compute Unicode character length of the top byte scalar.
    CharLen,
    /// Count all regex matches using compiled regex `rx_idx`.
    CountMatches(usize),
    /// Count distinct regex matches using compiled regex `rx_idx`.
    DistinctMatches(usize),
    /// Strip a literal affix from the top byte scalar.
    StripAffix(&'a [u8], AffixSide),
    /// Concatenate the top two byte scalars (`lhs` below `rhs`).
    Concat,
    /// Apply checked integer arithmetic to the top two numeric scalars.
    Arith(ArithOp),
    /// Encode the top `count` scalars into one canonical tuple byte scalar.
    Tuple(usize),
}

/// Evaluate a non-compound leaf or precomputed window `MatchValue` directly with zero allocation.
fn eval_leaf_val<'a, N>(
    expr: &'a MatchValue,
    ctx: &EvalCtx<'a, N>,
    cursors: &mut EvalCursors<'a>,
) -> Result<Scalar<'a>, EvalReject>
where
    N: Copy,
{
    match expr {
        MatchValue::Bytes(text) => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
            text.as_ref().as_bytes(),
        )))),
        MatchValue::ByteSet(_) | MatchValue::TupleSet(_) => {
            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(&[]))))
        }
        MatchValue::Number(num) => Ok(Scalar::Number(EvalInt(i64::from(*num)))),
        MatchValue::Read(slot, prop) => eval_read_val(*slot, *prop, ctx),
        MatchValue::Between(left_slot, right_slot) => {
            let left_bound = ctx
                .bindings
                .iter()
                .find(|entry| entry.slot == *left_slot)
                .ok_or(EvalReject::Undefined)?;
            let right_bound = ctx
                .bindings
                .iter()
                .find(|entry| entry.slot == *right_slot)
                .ok_or(EvalReject::Undefined)?;
            let sliced = slice_bytes(ctx.source, left_bound.end, right_bound.start)?;
            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
        }
        MatchValue::LeadingGap(slot) => {
            let bound = ctx
                .bindings
                .iter()
                .find(|entry| entry.slot == *slot)
                .ok_or(EvalReject::Undefined)?;
            scalars::leading_gap_scalar(ctx.source, bound.start)
        }
        MatchValue::TrailingGap(slot) => {
            let bound = ctx
                .bindings
                .iter()
                .find(|entry| entry.slot == *slot)
                .ok_or(EvalReject::Undefined)?;
            scalars::trailing_gap_scalar(ctx.source, bound.end)
        }
        MatchValue::AncestorCount(slot, kinds) => {
            let count = ctx
                .anc_count_queries
                .iter()
                .position(|query| query.slot == *slot && query.kinds.as_ref() == kinds.as_slice())
                .and_then(|query_idx| {
                    ctx.anc_counts
                        .iter()
                        .find(|entry| {
                            entry.slot == *slot && usize::from(entry.query_idx) == query_idx
                        })
                        .map(|entry| entry.count)
                })
                .unwrap_or(0);
            Ok(Scalar::Number(EvalInt(i64::from(count))))
        }
        MatchValue::ChildCount(..) => {
            let idx = cursors.cc_idx.0;
            cursors.cc_idx.0 += 1;
            let count = ctx
                .child_counts
                .get(idx)
                .copied()
                .ok_or(EvalReject::Undefined)?;
            Ok(Scalar::Number(count))
        }
        MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::FirstInFile(_)
        | MatchValue::PrevInFile(_)
        | MatchValue::PriorCountInFile(_)
        | MatchValue::CountInFile(_) => eval_window_val(expr, ctx, cursors),
        MatchValue::Path(_)
        | MatchValue::Tuple(_)
        | MatchValue::Lower(_)
        | MatchValue::NaturalKey(_)
        | MatchValue::CharLen(_)
        | MatchValue::CountMatches(..)
        | MatchValue::DistinctMatches(..)
        | MatchValue::StripPrefix(..)
        | MatchValue::StripSuffix(..)
        | MatchValue::Concat(..)
        | MatchValue::Add(..)
        | MatchValue::Subtract(..) => Err(EvalReject::Undefined),
    }
}

/// Apply one post-order reduction frame against the iterative value stack `values`.
fn apply_eval_frame<'a>(
    frame: &EvalFrame<'a>,
    expr_regexes: &[CompiledRegex],
    values: &mut Vec<Scalar<'a>>,
) -> Result<(), EvalReject> {
    match *frame {
        EvalFrame::Eval(_) => return Err(EvalReject::Undefined),
        EvalFrame::Lower => {
            let Some(Scalar::Bytes(bytes)) = values.pop() else {
                return Err(EvalReject::Undefined);
            };
            values.push(scalars::lower_scalar(SourceBytes(bytes.0.as_ref())));
        }
        EvalFrame::NaturalKey => {
            let Some(Scalar::Bytes(bytes)) = values.pop() else {
                return Err(EvalReject::Undefined);
            };
            values.push(scalars::natural_key_scalar(SourceBytes(bytes.0.as_ref()))?);
        }
        EvalFrame::CharLen => {
            let Some(Scalar::Bytes(bytes)) = values.pop() else {
                return Err(EvalReject::Undefined);
            };
            values.push(scalars::char_len_scalar(SourceBytes(bytes.0.as_ref()))?);
        }
        EvalFrame::CountMatches(idx) => {
            let Some(Scalar::Bytes(bytes)) = values.pop() else {
                return Err(EvalReject::Undefined);
            };
            let compiled = expr_regexes.get(idx).ok_or(EvalReject::Undefined)?;
            let count = regex_count_matches(compiled, SourceBytes(bytes.0.as_ref())).0;
            values.push(Scalar::Number(EvalInt(usize_to_i64(count)?)));
        }
        EvalFrame::DistinctMatches(idx) => {
            let Some(Scalar::Bytes(bytes)) = values.pop() else {
                return Err(EvalReject::Undefined);
            };
            let compiled = expr_regexes.get(idx).ok_or(EvalReject::Undefined)?;
            let count = scalars::regex_distinct_matches(compiled, SourceBytes(bytes.0.as_ref())).0;
            values.push(Scalar::Number(EvalInt(usize_to_i64(count)?)));
        }
        EvalFrame::StripAffix(fix, side) => {
            let Some(Scalar::Bytes(bytes)) = values.pop() else {
                return Err(EvalReject::Undefined);
            };
            values.push(scalars::apply_affix_scalar(bytes, SourceBytes(fix), side)?);
        }
        EvalFrame::Concat => {
            let (Some(Scalar::Bytes(right_bytes)), Some(Scalar::Bytes(left_bytes))) =
                (values.pop(), values.pop())
            else {
                return Err(EvalReject::Undefined);
            };
            let mut joined = Vec::with_capacity(left_bytes.0.len() + right_bytes.0.len());
            joined.extend_from_slice(left_bytes.0.as_ref());
            joined.extend_from_slice(right_bytes.0.as_ref());
            values.push(Scalar::Bytes(EvalBytes(Cow::Owned(joined))));
        }
        EvalFrame::Arith(op) => {
            let (Some(Scalar::Number(right_num)), Some(Scalar::Number(left_num))) =
                (values.pop(), values.pop())
            else {
                return Err(EvalReject::Undefined);
            };
            values.push(scalars::arith_scalar(left_num, right_num, op)?);
        }
        EvalFrame::Tuple(count) => {
            let base = values
                .len()
                .checked_sub(count)
                .ok_or(EvalReject::Undefined)?;
            let mut buf = TupleBuf(Vec::with_capacity(count * 16));
            for val in values.drain(base..) {
                scalars::encode_tuple_element(val, &mut buf)?;
            }
            values.push(Scalar::Bytes(EvalBytes(Cow::Owned(buf.0))));
        }
    }
    Ok(())
}

/// Return `Flag::Raised` when `expr` requires iterative post-order reduction.
#[inline]
const fn is_compound_val(expr: &MatchValue) -> Flag {
    if matches!(
        expr,
        MatchValue::Tuple(_)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Concat(..)
            | MatchValue::Add(..)
            | MatchValue::Subtract(..)
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Evaluate one `MatchValue` expression into a `Scalar` (zero recursion).
fn eval_val<'a, N>(
    expr: &'a MatchValue,
    ctx: &EvalCtx<'a, N>,
    cursors: &mut EvalCursors<'a>,
) -> Result<Scalar<'a>, EvalReject>
where
    N: Copy,
{
    if is_compound_val(expr) == Flag::Lowered {
        return eval_leaf_val(expr, ctx, cursors);
    }
    let mut frames = vec![EvalFrame::Eval(expr)];
    let mut values: Vec<Scalar<'a>> = Vec::with_capacity(4);
    while let Some(frame) = frames.pop() {
        let EvalFrame::Eval(cur) = frame else {
            apply_eval_frame(&frame, cursors.expr_regexes, &mut values)?;
            continue;
        };
        match cur {
            MatchValue::Lower(inner) => {
                frames.push(EvalFrame::Lower);
                frames.push(EvalFrame::Eval(inner));
            }
            MatchValue::NaturalKey(inner) => {
                frames.push(EvalFrame::NaturalKey);
                frames.push(EvalFrame::Eval(inner));
            }
            MatchValue::CharLen(inner) => {
                frames.push(EvalFrame::CharLen);
                frames.push(EvalFrame::Eval(inner));
            }
            MatchValue::CountMatches(inner, _) => {
                let idx = cursors.rx_idx.0;
                cursors.rx_idx.0 += 1;
                frames.push(EvalFrame::CountMatches(idx));
                frames.push(EvalFrame::Eval(inner));
            }
            MatchValue::DistinctMatches(inner, _) => {
                let idx = cursors.rx_idx.0;
                cursors.rx_idx.0 += 1;
                frames.push(EvalFrame::DistinctMatches(idx));
                frames.push(EvalFrame::Eval(inner));
            }
            MatchValue::StripPrefix(inner, fix) => {
                frames.push(EvalFrame::StripAffix(
                    fix.as_ref().as_bytes(),
                    AffixSide::Prefix,
                ));
                frames.push(EvalFrame::Eval(inner));
            }
            MatchValue::StripSuffix(inner, fix) => {
                frames.push(EvalFrame::StripAffix(
                    fix.as_ref().as_bytes(),
                    AffixSide::Suffix,
                ));
                frames.push(EvalFrame::Eval(inner));
            }
            MatchValue::Concat(lhs, rhs) => {
                frames.push(EvalFrame::Concat);
                frames.push(EvalFrame::Eval(rhs));
                frames.push(EvalFrame::Eval(lhs));
            }
            MatchValue::Add(lhs, rhs) => {
                frames.push(EvalFrame::Arith(ArithOp::Add));
                frames.push(EvalFrame::Eval(rhs));
                frames.push(EvalFrame::Eval(lhs));
            }
            MatchValue::Subtract(lhs, rhs) => {
                frames.push(EvalFrame::Arith(ArithOp::Sub));
                frames.push(EvalFrame::Eval(rhs));
                frames.push(EvalFrame::Eval(lhs));
            }
            MatchValue::Tuple(items) => {
                frames.push(EvalFrame::Tuple(items.len()));
                frames.extend(items.iter().rev().map(EvalFrame::Eval));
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
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => values.push(eval_leaf_val(cur, ctx, cursors)?),
        }
    }
    values.pop().ok_or(EvalReject::Undefined)
}

/// Evaluate one slot-bound `MatchProperty` read against `bound` and `ctx`.
fn eval_prop<'a, N>(
    bound: BoundSlot<N>,
    prop: MatchProperty,
    ctx: &EvalCtx<'a, N>,
) -> Result<Scalar<'a>, EvalReject>
where
    N: Copy,
{
    match prop {
        MatchProperty::File => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
            ctx.file.path.0.as_bytes(),
        )))),
        MatchProperty::FileExecutable => Ok(Scalar::Number(EvalInt(i64::from(
            ctx.file.executable == Flag::Raised,
        )))),
        MatchProperty::FileModule => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
            ctx.file.module.0.as_bytes(),
        )))),
        MatchProperty::FileReadable => Ok(Scalar::Number(EvalInt(i64::from(
            ctx.file.readable == Flag::Raised,
        )))),
        MatchProperty::FileLines => {
            let count = super::extent::logical_line_count_from_starts(ctx.source, ctx.line_starts);
            Ok(Scalar::Number(EvalInt(usize_to_i64(count)?)))
        }
        MatchProperty::Text => {
            let sliced = slice_bytes(ctx.source, bound.start, bound.end)?;
            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
        }
        MatchProperty::Op => {
            let span = ctx
                .ops
                .iter()
                .find(|entry| entry.slot == bound.slot)
                .ok_or(EvalReject::Undefined)?
                .span;
            let sliced = slice_bytes(ctx.source, span.start, span.end)?;
            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
        }
        MatchProperty::FieldIndex => {
            Ok(Scalar::Number(EvalInt(usize_to_i64(bound.field_index.0)?)))
        }
        MatchProperty::Start => Ok(Scalar::Number(EvalInt(i64::from(bound.start.0)))),
        MatchProperty::End => Ok(Scalar::Number(EvalInt(i64::from(bound.end.0)))),
        MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
            let pos = if prop == MatchProperty::EndLine {
                bound.end.0.saturating_sub(1).max(bound.start.0)
            } else {
                bound.start.0
            };
            let Ok(off) = usize::try_from(pos) else {
                return Err(EvalReject::Undefined);
            };
            if off > ctx.source.0.len() {
                return Err(EvalReject::Undefined);
            }
            let line = ctx.line_starts.partition_point(|st| st.0 <= off);
            let value = if prop == MatchProperty::Column {
                off - ctx
                    .line_starts
                    .get(line.checked_sub(1).ok_or(EvalReject::Undefined)?)
                    .ok_or(EvalReject::Undefined)?
                    .0
                    + 1
            } else {
                line
            };
            Ok(Scalar::Number(EvalInt(usize_to_i64(value)?)))
        }
        MatchProperty::Fact(fact_prop) => {
            let val = &ctx
                .facts
                .iter()
                .find(|fact| fact.slot == bound.slot && fact.prop == fact_prop)
                .ok_or(EvalReject::Undefined)?
                .val;
            match val {
                SyntaxValue::Number(num) => Ok(Scalar::Number(EvalInt(i64::from(*num)))),
                SyntaxValue::FloatOrder { key, precision } => {
                    Ok(Scalar::Float(EvalFloatKey(key.as_str()), precision))
                }
                SyntaxValue::Expression(expr_key) => Ok(Scalar::Expression(expr_key)),
                SyntaxValue::Absent
                | SyntaxValue::Text(_)
                | SyntaxValue::PatternStatus(_)
                | SyntaxValue::BindingState(_)
                | SyntaxValue::BindingAccess(_)
                | SyntaxValue::Items(_) => match syntax_value_bytes(val) {
                    FactBytes::Bytes(bytes) => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(bytes)))),
                    FactBytes::Absent => Err(EvalReject::Undefined),
                },
            }
        }
    }
}

/// Compare evaluated `lhs` and `rhs` scalars according to `cond.condition.comparison`.
fn compare_scalars(
    cond: &CompiledCondition,
    lhs: Scalar<'_>,
    rhs: Scalar<'_>,
) -> Result<(), EvalReject> {
    match cond.condition.comparison {
        Comparison::Matches | Comparison::Excludes | Comparison::Glob | Comparison::NotGlob => {
            let (Scalar::Bytes(bytes), ConditionRegex::Pattern(pattern)) = (lhs, &cond.regex)
            else {
                return Err(EvalReject::Undefined);
            };
            let want = matches!(
                cond.condition.comparison,
                Comparison::Matches | Comparison::Glob
            );
            if (scalars::regex_is_match(pattern, SourceBytes(&bytes.0)) == Flag::Raised) == want {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        Comparison::In | Comparison::NotIn => {
            let Scalar::Bytes(bytes) = lhs else {
                return Err(EvalReject::Undefined);
            };
            let want = cond.condition.comparison == Comparison::In;
            let hit = match (&cond.tuple_set, &cond.condition.right) {
                (CompiledTupleSet::Indexed(set), _) => set.contains(bytes.0.as_ref()),
                (CompiledTupleSet::None, MatchValue::ByteSet(values)) => values
                    .iter()
                    .any(|item| item.as_ref().as_bytes() == bytes.0.as_ref()),
                _ => return Err(EvalReject::Undefined),
            };
            if hit == want {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith => {
            let (Scalar::Bytes(left_bytes), Scalar::Bytes(right_bytes)) = (lhs, rhs) else {
                return Err(EvalReject::Undefined);
            };
            let hit = if matches!(
                cond.condition.comparison,
                Comparison::StartsWith | Comparison::NotStartsWith
            ) {
                left_bytes.0.starts_with(&right_bytes.0)
            } else {
                left_bytes.0.ends_with(&right_bytes.0)
            };
            if hit
                == matches!(
                    cond.condition.comparison,
                    Comparison::StartsWith | Comparison::EndsWith
                )
            {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        cmp @ (Comparison::Equal
        | Comparison::Unequal
        | Comparison::Less
        | Comparison::AtMost
        | Comparison::Greater
        | Comparison::AtLeast) => {
            let ord = match (&lhs, &rhs) {
                (Scalar::Number(left_num), Scalar::Number(right_num)) => left_num.cmp(right_num),
                (Scalar::Bytes(left_bytes), Scalar::Bytes(right_bytes)) => {
                    left_bytes.0.as_ref().cmp(right_bytes.0.as_ref())
                }
                (Scalar::Expression(left_expr), Scalar::Expression(right_expr)) => {
                    compare_expr_keys(left_expr, right_expr)
                }
                (
                    Scalar::Float(_, FloatPrecision::Inferred(inferred)),
                    Scalar::Float(right_key, FloatPrecision::Single),
                ) => inferred.as_str().cmp(right_key.0),
                (
                    Scalar::Float(left_key, FloatPrecision::Single),
                    Scalar::Float(_, FloatPrecision::Inferred(inferred)),
                ) => left_key.0.cmp(inferred.as_str()),
                (Scalar::Float(left_key, _), Scalar::Float(right_key, _)) => {
                    left_key.cmp(right_key)
                }
                _ => lhs.cmp(&rhs),
            };
            if apply_ord(cmp, ord) == Flag::Raised {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
    }
}
