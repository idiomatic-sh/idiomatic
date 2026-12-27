//! Leaf property reading, span slicing, and ancestor-count lookup helpers for scalar evaluation.

use super::super::types::{
    EvalBytes, EvalCtx, EvalFloatKey, EvalInt, EvalReject, FactView, Scalar,
};
use super::scalars;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use crate::direct_match::schema::internal::FactBytes;
use crate::direct_match::schema::{BoundSlot, SourceBytes};
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Count, Flag, KindBits, NameText, Offset};
use ryo_plan::pattern_plan::types::MatchProperty;
use std::borrow::Cow;

/// Convert a `usize` count into a signed 64-bit integer or reject as `Undefined`.
#[inline]
pub(super) fn usize_to_i64(count: usize) -> Result<i64, EvalReject> {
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

/// Look up `slot` in `bindings` using direct O(1) indexing when dense, checking remaining slots otherwise.
#[inline]
fn lookup_slot<N>(bindings: &[BoundSlot<N>], slot: Count) -> Result<BoundSlot<N>, EvalReject>
where
    N: Copy,
{
    if let Some(&entry) = bindings.get(slot.0)
        && entry.slot == slot
    {
        return Ok(entry);
    }
    for &entry in bindings {
        if entry.slot == slot {
            return Ok(entry);
        }
    }
    Err(EvalReject::Undefined)
}

/// Count non-overlapping matches of `regex` in `haystack`.
#[inline]
pub(super) fn regex_count_matches(regex: &CompiledRegex, haystack: SourceBytes<'_>) -> Count {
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

/// Evaluate a `MatchValue::Between` byte slice between two bound slots.
#[inline]
pub(super) fn eval_between<'a, N>(
    left_slot: Count,
    right_slot: Count,
    ctx: &EvalCtx<'a, N>,
) -> Result<Scalar<'a>, EvalReject>
where
    N: Copy,
{
    let left_bound = lookup_slot(ctx.bindings, left_slot)?;
    let right_bound = lookup_slot(ctx.bindings, right_slot)?;
    let sliced = slice_bytes(ctx.source, left_bound.end, right_bound.start)?;
    Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
}

/// Evaluate a `MatchValue::LeadingGap` whitespace slice preceding `slot`.
#[inline]
pub(super) fn eval_leading_gap<'a, N>(
    slot: Count,
    ctx: &EvalCtx<'a, N>,
) -> Result<Scalar<'a>, EvalReject>
where
    N: Copy,
{
    let bound = lookup_slot(ctx.bindings, slot)?;
    scalars::leading_gap_scalar(ctx.source, bound.start)
}

/// Evaluate a `MatchValue::TrailingGap` whitespace slice following `slot`.
#[inline]
pub(super) fn eval_trailing_gap<'a, N>(
    slot: Count,
    ctx: &EvalCtx<'a, N>,
) -> Result<Scalar<'a>, EvalReject>
where
    N: Copy,
{
    let bound = lookup_slot(ctx.bindings, slot)?;
    scalars::trailing_gap_scalar(ctx.source, bound.end)
}

/// Evaluate a precomputed `MatchValue::AncestorCount` lookup.
#[inline]
pub(super) fn eval_ancestor_count<N>(
    slot: Count,
    kinds: &[KindBits],
    ctx: &EvalCtx<'_, N>,
) -> Result<Scalar<'static>, EvalReject> {
    let mut query_idx = usize::MAX;
    for (idx, query) in ctx.anc_count_queries.iter().enumerate() {
        if query.slot == slot && query.kinds.as_ref() == kinds {
            query_idx = idx;
            break;
        }
    }
    if query_idx == usize::MAX {
        return Err(EvalReject::LibraryFault);
    }
    for entry in ctx.anc_counts {
        if entry.slot == slot && usize::from(entry.query_idx) == query_idx {
            return Ok(Scalar::Number(EvalInt(i64::from(entry.count))));
        }
    }
    Err(EvalReject::LibraryFault)
}

/// Evaluate a materialized semantic `MatchProperty::Fact` lookup for `slot`.
fn eval_fact_val<'a, N>(
    slot: Count,
    fact_prop: ryo_language::SyntaxProperty,
    ctx: &EvalCtx<'a, N>,
) -> Result<Scalar<'a>, EvalReject>
where
    N: Copy,
{
    let mut found = None;
    match ctx.facts {
        FactView::Direct(direct) => {
            for fact in direct {
                if fact.slot == slot && fact.prop == fact_prop {
                    found = Some(&fact.val);
                    break;
                }
            }
        }
        FactView::Shared(shared) => {
            for fact in shared {
                if fact.slot == slot && fact.prop == fact_prop {
                    found = Some(fact.val.as_ref());
                    break;
                }
            }
        }
    }
    let val = found.ok_or(EvalReject::Undefined)?;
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

/// Evaluate a file-level or slot-bound `MatchValue::Read` expression.
pub(super) fn eval_read_val<'a, N>(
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
        MatchProperty::Text => {
            let bound = lookup_slot(ctx.bindings, slot)?;
            let sliced = slice_bytes(ctx.source, bound.start, bound.end)?;
            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
        }
        MatchProperty::Op => {
            let bound = lookup_slot(ctx.bindings, slot)?;
            let mut found = None;
            for entry in ctx.ops {
                if entry.slot == bound.slot {
                    found = Some(entry.span);
                    break;
                }
            }
            let span = found.ok_or(EvalReject::Undefined)?;
            let sliced = slice_bytes(ctx.source, span.start, span.end)?;
            Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
        }
        MatchProperty::FieldIndex => {
            let bound = lookup_slot(ctx.bindings, slot)?;
            Ok(Scalar::Number(EvalInt(usize_to_i64(bound.field_index.0)?)))
        }
        MatchProperty::Start => {
            let bound = lookup_slot(ctx.bindings, slot)?;
            Ok(Scalar::Number(EvalInt(i64::from(bound.start.0))))
        }
        MatchProperty::End => {
            let bound = lookup_slot(ctx.bindings, slot)?;
            Ok(Scalar::Number(EvalInt(i64::from(bound.end.0))))
        }
        MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
            let bound = lookup_slot(ctx.bindings, slot)?;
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
            let bound = lookup_slot(ctx.bindings, slot)?;
            eval_fact_val(bound.slot, fact_prop, ctx)
        }
    }
}
