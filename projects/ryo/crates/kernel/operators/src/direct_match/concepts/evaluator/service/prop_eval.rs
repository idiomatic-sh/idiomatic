//! Leaf property reading, span slicing, and ancestor-count lookup helpers for scalar evaluation.

use super::super::schema::{
    BindingsView, BoundLookup, EvalBytes, EvalFloatKey, EvalInt, EvalReject, Scalar,
};
use super::super::types::{EvalCtx, FactView};
use super::{extent, policy, scalars};
use crate::direct_match::concepts::program_ir::schema::FactBytes;
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, SourceBytes};
use crate::direct_match::schema::BoundSlot;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Count, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::MatchProperty;
use std::borrow::Cow;

/// Convert a `Count` into a signed 64-bit `EvalInt` or reject as `Undefined`.
#[inline]
pub(super) fn count_to_eval_int(count: Count) -> Result<EvalInt, EvalReject> {
    let Ok(num) = i64::try_from(count.0) else {
        return Err(EvalReject::Undefined);
    };
    Ok(EvalInt(num))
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

/// Look up `slot` in `bindings` using direct O(1) indexing when dense, checking remaining slots otherwise.
#[inline]
fn lookup_slot<N>(bindings: BindingsView<'_, N>, slot: Count) -> Result<BoundSlot<N>, EvalReject>
where
    N: Copy,
{
    match policy::find_bound_slot(bindings, slot) {
        BoundLookup::Found(entry) => Ok(entry),
        BoundLookup::Absent => Err(EvalReject::Undefined),
    }
}

/// Count non-overlapping matches of `regex` in `haystack`.
#[inline]
pub(super) fn regex_count_matches(regex: &CompiledRegex, haystack: SourceBytes<'_>) -> Count {
    let total = match regex {
        CompiledRegex::Full(data) => data.regex.0.find_iter(haystack.0).count(),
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

impl<'a, N> EvalCtx<'a, N>
where
    N: Copy,
{
    /// Evaluate a `MatchValue::Between` byte slice between two bound slots.
    #[inline]
    pub(super) fn eval_between(
        &self,
        left_slot: Count,
        right_slot: Count,
    ) -> Result<Scalar<'a>, EvalReject> {
        let left_bound = lookup_slot(self.bindings, left_slot)?;
        let right_bound = lookup_slot(self.bindings, right_slot)?;
        let sliced = slice_bytes(self.source, left_bound.end, right_bound.start)?;
        Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
    }

    /// Evaluate a `MatchValue::LeadingGap` whitespace slice preceding `slot`.
    #[inline]
    pub(super) fn eval_leading_gap(&self, slot: Count) -> Result<Scalar<'a>, EvalReject> {
        let bound = lookup_slot(self.bindings, slot)?;
        scalars::leading_gap_scalar(self.source, bound.start)
    }

    /// Evaluate a `MatchValue::TrailingGap` whitespace slice following `slot`.
    #[inline]
    pub(super) fn eval_trailing_gap(&self, slot: Count) -> Result<Scalar<'a>, EvalReject> {
        let bound = lookup_slot(self.bindings, slot)?;
        scalars::trailing_gap_scalar(self.source, bound.end)
    }

    /// Evaluate a precomputed `MatchValue::AncestorCount` lookup.
    #[inline]
    pub(super) fn eval_ancestor_count(
        &self,
        slot: Count,
        kinds: &[KindBits],
    ) -> Result<Scalar<'static>, EvalReject> {
        let mut query_idx = usize::MAX;
        for (idx, query) in self.anc_count_queries.iter().enumerate() {
            if query.slot == slot && query.kinds.as_ref() == kinds {
                query_idx = idx;
                break;
            }
        }
        if query_idx == usize::MAX {
            return Err(EvalReject::LibraryFault);
        }
        for entry in self.anc_counts {
            if entry.slot == slot && usize::from(entry.query_idx) == query_idx {
                return Ok(Scalar::Number(EvalInt(i64::from(entry.count))));
            }
        }
        Err(EvalReject::LibraryFault)
    }

    /// Evaluate a materialized semantic `MatchProperty::Fact` lookup for `slot`.
    fn eval_fact_val(
        &self,
        slot: Count,
        fact_prop: SyntaxProperty,
    ) -> Result<Scalar<'a>, EvalReject> {
        let mut found = None;
        match self.facts {
            FactView::Direct(direct) => {
                for fact in direct {
                    if fact.direct_slot == slot && fact.direct_prop == fact_prop {
                        found = Some(&fact.direct_val);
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
            FactView::Appended { prefix, tail } => {
                for fact in prefix {
                    if fact.slot == slot && fact.prop == fact_prop {
                        found = Some(fact.val.as_ref());
                        break;
                    }
                }
                if found.is_none() && tail.slot == slot && tail.prop == fact_prop {
                    found = Some(tail.val.as_ref());
                }
            }
        }
        let val = found.ok_or(EvalReject::Undefined)?;
        match val {
            SyntaxValue::Number(num) => Ok(Scalar::Number(EvalInt(i64::from(*num)))),
            SyntaxValue::FloatOrder { key, precision } => {
                Ok(Scalar::Float(EvalFloatKey(key.as_bytes()), precision))
            }
            SyntaxValue::Expression(expr_key) => Ok(Scalar::Expression(expr_key)),
            SyntaxValue::Absent
            | SyntaxValue::Text(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Items(_) => match FactBytes::from(val) {
                FactBytes::Bytes(bytes) => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(bytes)))),
                FactBytes::Absent => Err(EvalReject::Undefined),
            },
        }
    }

    /// Evaluate a file-level or slot-bound `MatchValue::Read` expression.
    pub(super) fn eval_read_val(
        &self,
        slot: Count,
        prop: MatchProperty,
    ) -> Result<Scalar<'a>, EvalReject> {
        match prop {
            MatchProperty::File => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
                self.file.path.0.as_bytes(),
            )))),
            MatchProperty::FileExecutable => Ok(Scalar::Number(EvalInt(i64::from(
                self.file.executable == Flag::Raised,
            )))),
            MatchProperty::FileModule => Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(
                self.file.module.0.as_bytes(),
            )))),
            MatchProperty::FileReadable => Ok(Scalar::Number(EvalInt(i64::from(
                self.file.readable == Flag::Raised,
            )))),
            MatchProperty::FileLines => {
                let count = extent::logical_line_count_from_starts(self.source, self.line_starts);
                Ok(Scalar::Number(count_to_eval_int(Count(count.0))?))
            }
            MatchProperty::Text => {
                let bound = lookup_slot(self.bindings, slot)?;
                let sliced = slice_bytes(self.source, bound.start, bound.end)?;
                Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
            }
            MatchProperty::Op => {
                let bound = lookup_slot(self.bindings, slot)?;
                let mut found = None;
                for entry in self.ops {
                    if entry.slot == bound.slot {
                        found = Some(entry.span);
                        break;
                    }
                }
                let span = found.ok_or(EvalReject::Undefined)?;
                let sliced = slice_bytes(self.source, span.start, span.end)?;
                Ok(Scalar::Bytes(EvalBytes(Cow::Borrowed(sliced.0))))
            }
            MatchProperty::FieldIndex => {
                let bound = lookup_slot(self.bindings, slot)?;
                Ok(Scalar::Number(count_to_eval_int(bound.field_index)?))
            }
            MatchProperty::Start => {
                let bound = lookup_slot(self.bindings, slot)?;
                Ok(Scalar::Number(EvalInt(i64::from(bound.start.0))))
            }
            MatchProperty::End => {
                let bound = lookup_slot(self.bindings, slot)?;
                Ok(Scalar::Number(EvalInt(i64::from(bound.end.0))))
            }
            MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
                let bound = lookup_slot(self.bindings, slot)?;
                let pos = if prop == MatchProperty::EndLine {
                    bound.end.0.saturating_sub(1).max(bound.start.0)
                } else {
                    bound.start.0
                };
                let Ok(off) = usize::try_from(pos) else {
                    return Err(EvalReject::Undefined);
                };
                if off > self.source.0.len() {
                    return Err(EvalReject::Undefined);
                }
                let line = self.line_starts.partition_point(|st| st.0 <= off);
                let value = if prop == MatchProperty::Column {
                    off - self
                        .line_starts
                        .get(line.checked_sub(1).ok_or(EvalReject::Undefined)?)
                        .ok_or(EvalReject::Undefined)?
                        .0
                        + 1
                } else {
                    line
                };
                Ok(Scalar::Number(count_to_eval_int(Count(value))?))
            }
            MatchProperty::Fact(fact_prop) => {
                let bound = lookup_slot(self.bindings, slot)?;
                self.eval_fact_val(bound.slot, fact_prop)
            }
        }
    }
}
