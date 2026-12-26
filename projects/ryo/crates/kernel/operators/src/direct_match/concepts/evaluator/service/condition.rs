//! Pure scalar expression, condition, window-aggregate, and collection-item helpers for `evaluator`.

use super::super::types::{
    AffixSide, ArithOp, EvalBytes, EvalCtx, EvalFloatKey, EvalInt, EvalReject, Scalar, TupleBuf,
};
use super::scalars;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::{
    BoundSlot, CompiledCondition, CompiledTupleSet, ConditionRegex, FactBytes, SourceBytes,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, ExpressionKey, FloatPrecision, SyntaxValue,
};
use ryo_language::{Count, Flag, NameText, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue, Series};
use std::borrow::Cow;
use std::cmp::Ordering;

#[inline]
pub(super) fn slice_bytes(
    src: SourceBytes<'_>,
    st: Offset,
    en: Offset,
) -> Result<SourceBytes<'_>, EvalReject> {
    let lo = usize::try_from(st.0).map_err(|_| EvalReject::Undefined)?;
    let hi = usize::try_from(en.0).map_err(|_| EvalReject::Undefined)?;
    src.0
        .get(lo..hi)
        .map(SourceBytes)
        .ok_or(EvalReject::Undefined)
}

#[inline]
pub(super) const fn apply_ord(op: Comparison, ord: Ordering) -> Flag {
    let matched = match op {
        Comparison::Equal => matches!(ord, Ordering::Equal),
        Comparison::Unequal => !matches!(ord, Ordering::Equal),
        Comparison::Less => matches!(ord, Ordering::Less),
        Comparison::Greater => matches!(ord, Ordering::Greater),
        Comparison::AtMost => !matches!(ord, Ordering::Greater),
        Comparison::AtLeast => !matches!(ord, Ordering::Less),
        _ => false,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

#[inline]
pub(super) fn syntax_value_bytes(val: &SyntaxValue) -> FactBytes<'_> {
    match val {
        SyntaxValue::BindingState(v) => FactBytes::Bytes(NameText::from(*v).0.as_bytes()),
        SyntaxValue::BindingAccess(v) => FactBytes::Bytes(NameText::from(*v).0.as_bytes()),
        SyntaxValue::PatternStatus(v) => FactBytes::Bytes(NameText::from(*v).0.as_bytes()),
        SyntaxValue::Text(t) => FactBytes::Bytes(t.as_bytes()),
        _ => FactBytes::Absent,
    }
}

#[inline]
pub(super) fn compare_expr_keys(a: &ExpressionKey, b: &ExpressionKey) -> Ordering {
    if Compatibility::from((a, b)) == Compatibility::Compatible {
        Ordering::Equal
    } else {
        a.cmp(b)
    }
}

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

pub(super) fn has_window_expr(v: &MatchValue) -> Flag {
    match v {
        MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::FirstInFile(_)
        | MatchValue::PrevInFile(_)
        | MatchValue::PriorCountInFile(_)
        | MatchValue::CountInFile(_) => Flag::Raised,
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _) => has_window_expr(i),
        MatchValue::Tuple(items) => {
            if items.iter().any(|it| has_window_expr(it) == Flag::Raised) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if has_window_expr(a) == Flag::Raised {
                Flag::Raised
            } else {
                has_window_expr(b)
            }
        }
        _ => Flag::Lowered,
    }
}

pub(super) fn needs_line_index(v: &MatchValue) -> Flag {
    match v {
        MatchValue::Read(
            _,
            MatchProperty::Line
            | MatchProperty::EndLine
            | MatchProperty::Column
            | MatchProperty::FileLines,
        ) => Flag::Raised,
        MatchValue::Maximum(Series::Value(i)) | MatchValue::DistinctCount(Series::Value(i)) => {
            needs_line_index(i)
        }
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => needs_line_index(i),
        MatchValue::Tuple(items) => {
            if items.iter().any(|it| needs_line_index(it) == Flag::Raised) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if needs_line_index(a) == Flag::Raised {
                Flag::Raised
            } else {
                needs_line_index(b)
            }
        }
        _ => Flag::Lowered,
    }
}

pub(super) fn collect_op_slots(v: &MatchValue, out: &mut Vec<Count>) {
    match v {
        MatchValue::Read(slot, MatchProperty::Op) => {
            if !out.contains(slot) {
                out.push(*slot);
            }
        }
        MatchValue::Maximum(Series::Value(i)) | MatchValue::DistinctCount(Series::Value(i)) => {
            collect_op_slots(i, out);
        }
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => collect_op_slots(i, out),
        MatchValue::Tuple(items) => {
            for it in items {
                collect_op_slots(it, out);
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            collect_op_slots(a, out);
            collect_op_slots(b, out);
        }
        _ => {}
    }
}

pub(super) fn eval_cond<N: Copy>(
    cond: &CompiledCondition,
    ctx: &EvalCtx<'_, N>,
) -> Result<(), EvalReject> {
    eval_cond_with_windows(cond, ctx, &[])
}

pub(super) fn eval_cond_with_windows<N: Copy>(
    cond: &CompiledCondition,
    ctx: &EvalCtx<'_, N>,
    win_vals: &[Result<Scalar<'static>, EvalReject>],
) -> Result<(), EvalReject> {
    let mut rx_idx = Count(0);
    let mut win_idx = Count(0);
    let mut cc_idx = Count(0);
    let l = eval_val(
        &cond.condition.left,
        ctx,
        &cond.expr_regexes,
        &mut rx_idx,
        win_vals,
        &mut win_idx,
        &mut cc_idx,
    )?;
    let r = eval_val(
        &cond.condition.right,
        ctx,
        &cond.expr_regexes,
        &mut rx_idx,
        win_vals,
        &mut win_idx,
        &mut cc_idx,
    )?;
    compare_scalars(cond, l, r)
}

pub(super) fn eval_scalar_owned<N: Copy>(
    e: &MatchValue,
    ctx: &EvalCtx<'_, N>,
    expr_regexes: &[CompiledRegex],
    rx_idx: &mut Count,
) -> Result<Scalar<'static>, EvalReject> {
    let mut win_idx = Count(0);
    let mut cc_idx = Count(0);
    match eval_val(e, ctx, expr_regexes, rx_idx, &[], &mut win_idx, &mut cc_idx)? {
        Scalar::Number(n) => Ok(Scalar::Number(n)),
        Scalar::Bytes(b) => Ok(Scalar::Bytes(EvalBytes(Cow::Owned(b.0.into_owned())))),
        Scalar::Expression(_) | Scalar::Float(..) => Err(EvalReject::Undefined),
    }
}

fn eval_val<'a, N: Copy>(
    e: &'a MatchValue,
    ctx: &EvalCtx<'a, N>,
    expr_regexes: &[CompiledRegex],
    rx_idx: &mut Count,
    win_vals: &'a [Result<Scalar<'static>, EvalReject>],
    win_idx: &mut Count,
    cc_idx: &mut Count,
) -> Result<Scalar<'a>, EvalReject> {
    match e {
        MatchValue::Bytes(t) => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
            t.as_ref().as_bytes(),
        )))),
        MatchValue::ByteSet(_) | MatchValue::TupleSet(_) => {
            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(&[]))))
        }
        MatchValue::Tuple(items) => {
            let mut buf = TupleBuf(Vec::with_capacity(items.len() * 16));
            for item in items {
                let val = eval_val(item, ctx, expr_regexes, rx_idx, win_vals, win_idx, cc_idx)?;
                scalars::encode_tuple_element(val, &mut buf)?;
            }
            Ok(Scalar::Bytes(EvalBytes(Cow::Owned(buf.0))))
        }
        MatchValue::Path(_) => Err(EvalReject::Undefined),
        MatchValue::Number(n) => Ok(Scalar::Number(EvalInt(i64::from(*n)))),
        MatchValue::Read(_, MatchProperty::File) => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
            ctx.file.path.0.as_bytes(),
        )))),
        MatchValue::Read(_, MatchProperty::FileExecutable) => Ok(Scalar::Number(EvalInt(
            i64::from(ctx.file.executable == Flag::Raised),
        ))),
        MatchValue::Read(_, MatchProperty::FileModule) => Ok(Scalar::Bytes(EvalBytes(
            Cow::Borrowed(ctx.file.module.0.as_bytes()),
        ))),
        MatchValue::Read(_, MatchProperty::FileReadable) => Ok(Scalar::Number(EvalInt(
            i64::from(ctx.file.readable == Flag::Raised),
        ))),
        MatchValue::Read(_, MatchProperty::FileLines) => {
            let count = if ctx.source.0.is_empty() {
                0
            } else if ctx.source.0.last() == Some(&b'\n') {
                ctx.line_starts.len().saturating_sub(1)
            } else {
                ctx.line_starts.len()
            };
            let n = i64::try_from(count).map_err(|_| EvalReject::Undefined)?;
            Ok(Scalar::Number(EvalInt(n)))
        }
        MatchValue::Read(sl, prop) => eval_prop(
            ctx.bindings
                .iter()
                .find(|s| s.slot == *sl)
                .copied()
                .ok_or(EvalReject::Undefined)?,
            *prop,
            ctx,
        ),
        MatchValue::Between(l, r) => {
            let lb = ctx
                .bindings
                .iter()
                .find(|s| s.slot == *l)
                .ok_or(EvalReject::Undefined)?;
            let rb = ctx
                .bindings
                .iter()
                .find(|s| s.slot == *r)
                .ok_or(EvalReject::Undefined)?;
            let sliced = slice_bytes(ctx.source, lb.end, rb.start)?;
            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
        }
        MatchValue::LeadingGap(sl) => {
            let b = ctx
                .bindings
                .iter()
                .find(|s| s.slot == *sl)
                .ok_or(EvalReject::Undefined)?;
            scalars::leading_gap_scalar(ctx.source, b.start)
        }
        MatchValue::TrailingGap(sl) => {
            let b = ctx
                .bindings
                .iter()
                .find(|s| s.slot == *sl)
                .ok_or(EvalReject::Undefined)?;
            scalars::trailing_gap_scalar(ctx.source, b.end)
        }
        MatchValue::AncestorCount(sl, kinds) => {
            let count = ctx
                .anc_kinds
                .iter()
                .find(|entry| entry.slot == *sl)
                .map_or(0_usize, |entry| {
                    entry.kinds.iter().filter(|k| kinds.contains(k)).count()
                });
            let n = i64::try_from(count).map_err(|_| EvalReject::Undefined)?;
            Ok(Scalar::Number(EvalInt(n)))
        }
        MatchValue::ChildCount(..) => {
            let idx = cc_idx.0;
            cc_idx.0 += 1;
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
        | MatchValue::CountInFile(_) => {
            rx_idx.0 += scalars::count_expr_regexes(e).0;
            cc_idx.0 += scalars::count_child_counts(e).0;
            if win_vals.is_empty() {
                Ok(Scalar::Number(ctx.window?))
            } else {
                let idx = win_idx.0;
                win_idx.0 += 1;
                match win_vals.get(idx).ok_or(EvalReject::Undefined)? {
                    Ok(Scalar::Number(n)) => Ok(Scalar::Number(*n)),
                    Ok(Scalar::Bytes(b)) => {
                        Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(b.0.as_ref()))))
                    }
                    Ok(Scalar::Float(k, p)) => Ok(Scalar::Float(*k, *p)),
                    Ok(Scalar::Expression(ek)) => Ok(Scalar::Expression(*ek)),
                    Err(err) => Err(*err),
                }
            }
        }
        MatchValue::Lower(i) => {
            let Scalar::Bytes(b) = eval_val(i, ctx, expr_regexes, rx_idx, win_vals, win_idx, cc_idx)?
            else {
                return Err(EvalReject::Undefined);
            };
            scalars::lower_scalar(SourceBytes(b.0.as_ref()))
        }
        MatchValue::NaturalKey(i) => {
            let Scalar::Bytes(b) = eval_val(i, ctx, expr_regexes, rx_idx, win_vals, win_idx, cc_idx)?
            else {
                return Err(EvalReject::Undefined);
            };
            scalars::natural_key_scalar(SourceBytes(b.0.as_ref()))
        }
        MatchValue::CharLen(i) => {
            let Scalar::Bytes(b) = eval_val(i, ctx, expr_regexes, rx_idx, win_vals, win_idx, cc_idx)?
            else {
                return Err(EvalReject::Undefined);
            };
            scalars::char_len_scalar(SourceBytes(b.0.as_ref()))
        }
        MatchValue::CountMatches(i, _) | MatchValue::DistinctMatches(i, _) => {
            let idx = rx_idx.0;
            rx_idx.0 += 1;
            let Scalar::Bytes(b) = eval_val(i, ctx, expr_regexes, rx_idx, win_vals, win_idx, cc_idx)?
            else {
                return Err(EvalReject::Undefined);
            };
            let compiled = expr_regexes.get(idx).ok_or(EvalReject::Undefined)?;
            let count = if matches!(e, MatchValue::CountMatches(..)) {
                regex_count_matches(compiled, SourceBytes(b.0.as_ref())).0
            } else {
                scalars::regex_distinct_matches(compiled, SourceBytes(b.0.as_ref())).0
            };
            let n = i64::try_from(count).map_err(|_| EvalReject::Undefined)?;
            Ok(Scalar::Number(EvalInt(n)))
        }
        MatchValue::StripPrefix(i, fix) | MatchValue::StripSuffix(i, fix) => {
            let Scalar::Bytes(b) = eval_val(i, ctx, expr_regexes, rx_idx, win_vals, win_idx, cc_idx)?
            else {
                return Err(EvalReject::Undefined);
            };
            scalars::apply_affix_scalar(
                b,
                SourceBytes(fix.as_ref().as_bytes()),
                if matches!(e, MatchValue::StripPrefix(..)) {
                    AffixSide::Prefix
                } else {
                    AffixSide::Suffix
                },
            )
        }
        MatchValue::Concat(l, r) => {
            let (Scalar::Bytes(a), Scalar::Bytes(b)) = (
                eval_val(l, ctx, expr_regexes, rx_idx, win_vals, win_idx, cc_idx)?,
                eval_val(r, ctx, expr_regexes, rx_idx, win_vals, win_idx, cc_idx)?,
            ) else {
                return Err(EvalReject::Undefined);
            };
            let mut joined = Vec::with_capacity(a.0.len() + b.0.len());
            joined.extend_from_slice(a.0.as_ref());
            joined.extend_from_slice(b.0.as_ref());
            Ok(Scalar::Bytes(EvalBytes(Cow::Owned(joined))))
        }
        MatchValue::Add(l, r) | MatchValue::Subtract(l, r) => {
            let (Scalar::Number(a), Scalar::Number(b)) = (
                eval_val(l, ctx, expr_regexes, rx_idx, win_vals, win_idx, cc_idx)?,
                eval_val(r, ctx, expr_regexes, rx_idx, win_vals, win_idx, cc_idx)?,
            ) else {
                return Err(EvalReject::Undefined);
            };
            scalars::arith_scalar(
                a,
                b,
                if matches!(e, MatchValue::Add(..)) {
                    ArithOp::Add
                } else {
                    ArithOp::Sub
                },
            )
        }
    }
}

fn eval_prop<'a, N: Copy>(
    s: BoundSlot<N>,
    p: MatchProperty,
    ctx: &EvalCtx<'a, N>,
) -> Result<Scalar<'a>, EvalReject> {
    match p {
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
            let n = i64::try_from(ctx.line_starts.len()).map_err(|_| EvalReject::Undefined)?;
            Ok(Scalar::Number(EvalInt(n)))
        }
        MatchProperty::Text => {
            let sliced = slice_bytes(ctx.source, s.start, s.end)?;
            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
        }
        MatchProperty::Op => {
            let span = ctx
                .ops
                .iter()
                .find(|entry| entry.slot == s.slot)
                .ok_or(EvalReject::Undefined)?
                .span;
            let sliced = slice_bytes(ctx.source, span.start, span.end)?;
            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
        }
        MatchProperty::FieldIndex => {
            let n = i64::try_from(s.field_index.0).map_err(|_| EvalReject::Undefined)?;
            Ok(Scalar::Number(EvalInt(n)))
        }
        MatchProperty::Start => Ok(Scalar::Number(EvalInt(i64::from(s.start.0)))),
        MatchProperty::End => Ok(Scalar::Number(EvalInt(i64::from(s.end.0)))),
        MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
            let pos = if p == MatchProperty::EndLine {
                s.end.0.saturating_sub(1).max(s.start.0)
            } else {
                s.start.0
            };
            let off = usize::try_from(pos).map_err(|_| EvalReject::Undefined)?;
            if off > ctx.source.0.len() {
                return Err(EvalReject::Undefined);
            }
            let line = ctx.line_starts.partition_point(|st| st.0 <= off);
            let v = if p == MatchProperty::Column {
                off - ctx
                    .line_starts
                    .get(line.checked_sub(1).ok_or(EvalReject::Undefined)?)
                    .ok_or(EvalReject::Undefined)?
                    .0
                    + 1
            } else {
                line
            };
            let n = i64::try_from(v).map_err(|_| EvalReject::Undefined)?;
            Ok(Scalar::Number(EvalInt(n)))
        }
        MatchProperty::Fact(fp) => {
            let val = &ctx
                .facts
                .iter()
                .find(|f| f.slot == s.slot && f.prop == fp)
                .ok_or(EvalReject::Undefined)?
                .val;
            match val {
                SyntaxValue::Number(n) => Ok(Scalar::Number(EvalInt(i64::from(*n)))),
                SyntaxValue::FloatOrder { key, precision } => {
                    Ok(Scalar::Float(EvalFloatKey(key.as_str()), precision))
                }
                SyntaxValue::Expression(ek) => Ok(Scalar::Expression(ek)),
                _ => match syntax_value_bytes(val) {
                    FactBytes::Bytes(b) => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(b)))),
                    FactBytes::Absent => Err(EvalReject::Undefined),
                },
            }
        }
    }
}

#[inline]
pub(super) fn regex_count_matches(re: &CompiledRegex, hay: SourceBytes<'_>) -> Count {
    let total = match re {
        CompiledRegex::Full { regex, .. } => regex.find_iter(hay.0).count(),
        CompiledRegex::StartsWith(_)
        | CompiledRegex::EndsWith(_)
        | CompiledRegex::ExactOneOf(_)
        | CompiledRegex::SingleByteClass(_) => {
            usize::from(scalars::regex_is_match(re, hay) == Flag::Raised)
        }
    };
    Count(total)
}

pub(super) fn compare_scalars(
    cond: &CompiledCondition,
    l: Scalar<'_>,
    r: Scalar<'_>,
) -> Result<(), EvalReject> {
    match cond.condition.comparison {
        Comparison::Matches
        | Comparison::Excludes
        | Comparison::Glob
        | Comparison::NotGlob => {
            let (Scalar::Bytes(b), ConditionRegex::Pattern(p)) = (l, &cond.regex) else {
                return Err(EvalReject::Undefined);
            };
            let want = matches!(
                cond.condition.comparison,
                Comparison::Matches | Comparison::Glob
            );
            if (scalars::regex_is_match(p, SourceBytes(&b.0)) == Flag::Raised) == want {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
        Comparison::In | Comparison::NotIn => {
            let Scalar::Bytes(b) = l else {
                return Err(EvalReject::Undefined);
            };
            let want = cond.condition.comparison == Comparison::In;
            let hit = match (&cond.tuple_set, &cond.condition.right) {
                (CompiledTupleSet::Indexed(set), _) => set.contains(b.0.as_ref()),
                (CompiledTupleSet::None, MatchValue::ByteSet(vs)) => {
                    vs.iter().any(|v| v.as_ref().as_bytes() == b.0.as_ref())
                }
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
            let (Scalar::Bytes(a), Scalar::Bytes(b)) = (l, r) else {
                return Err(EvalReject::Undefined);
            };
            let hit = if matches!(
                cond.condition.comparison,
                Comparison::StartsWith | Comparison::NotStartsWith
            ) {
                a.0.starts_with(&b.0)
            } else {
                a.0.ends_with(&b.0)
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
        cmp => {
            let ord = match (&l, &r) {
                (Scalar::Number(a), Scalar::Number(b)) => a.cmp(b),
                (Scalar::Bytes(a), Scalar::Bytes(b)) => a.0.as_ref().cmp(b.0.as_ref()),
                (Scalar::Expression(a), Scalar::Expression(b)) => compare_expr_keys(a, b),
                (
                    Scalar::Float(_, FloatPrecision::Inferred(s)),
                    Scalar::Float(b, FloatPrecision::Single),
                ) => s.as_str().cmp(b.0),
                (
                    Scalar::Float(a, FloatPrecision::Single),
                    Scalar::Float(_, FloatPrecision::Inferred(s)),
                ) => a.0.cmp(s.as_str()),
                (Scalar::Float(a, _), Scalar::Float(b, _)) => a.cmp(b),
                _ => l.cmp(&r),
            };
            if apply_ord(cmp, ord) == Flag::Raised {
                Ok(())
            } else {
                Err(EvalReject::Mismatch)
            }
        }
    }
}

pub(super) fn eval_file_cond(
    cond: &CompiledCondition,
    ctx: &EvalCtx<'_, ()>,
) -> Result<(), EvalReject> {
    eval_cond(cond, ctx)
}
