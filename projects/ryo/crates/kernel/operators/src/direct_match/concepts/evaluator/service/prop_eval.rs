//! Leaf property reading, condition metadata queries, and shared `MatchValue` traversal helpers.

use super::super::schema::{BindingsView, BoundLookup, EvalBytes, EvalInt, EvalReject, Scalar};
use super::super::types::EvalCtx;
use super::{extent, policy, scalars};
use crate::direct_match::concepts::program_ir::schema::FactBytes;
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, SourceBytes};
use crate::direct_match::schema::BoundSlot;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Count, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{MatchProperty, MatchValue};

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

/// Look up `slot` in `bindings` using dense O(1) indexing with linear fallback.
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

/// Return whether evaluating `expr` requires the physical line-start offset index (zero-alloc on leaves).
pub(super) fn needs_line_index(expr: &MatchValue) -> Flag {
    let is_line = |val: &MatchValue| {
        matches!(
            val,
            MatchValue::Read(
                _,
                MatchProperty::Line
                    | MatchProperty::EndLine
                    | MatchProperty::Column
                    | MatchProperty::FileLines
            )
        )
    };
    if is_line(expr) {
        return Flag::Raised;
    }
    if scalars::is_non_window_leaf(expr) == Flag::Raised {
        return Flag::Lowered;
    }
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        if is_line(cur) {
            return Flag::Raised;
        }
        scalars::push_all_value_children(cur, &mut stack);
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
    if scalars::is_non_window_leaf(expr) == Flag::Raised {
        return;
    }
    let mut seen: FxHashSet<Count> = FxHashSet::with_hasher(FxBuildHasher);
    seen.extend(out.iter().copied());
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        if let MatchValue::Read(slot, MatchProperty::Op) = cur {
            if seen.insert(*slot) {
                out.push(*slot);
            }
        } else {
            scalars::push_all_value_children(cur, &mut stack);
        }
    }
}

/// Count non-overlapping matches of `regex` in `haystack`.
#[inline]
pub(super) fn regex_count_matches(regex: &CompiledRegex, haystack: SourceBytes<'_>) -> Count {
    Count(match regex {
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
    })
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
        let left = lookup_slot(self.bindings, left_slot)?;
        let right = lookup_slot(self.bindings, right_slot)?;
        Ok(Scalar::Bytes(EvalBytes(
            slice_bytes(self.source, left.end, right.start)?.0,
        )))
    }

    /// Evaluate a `MatchValue::LeadingGap` whitespace slice preceding `slot`.
    #[inline]
    pub(super) fn eval_leading_gap(&self, slot: Count) -> Result<Scalar<'a>, EvalReject> {
        scalars::leading_gap_scalar(self.source, lookup_slot(self.bindings, slot)?.start)
    }

    /// Evaluate a `MatchValue::TrailingGap` whitespace slice following `slot`.
    #[inline]
    pub(super) fn eval_trailing_gap(&self, slot: Count) -> Result<Scalar<'a>, EvalReject> {
        scalars::trailing_gap_scalar(self.source, lookup_slot(self.bindings, slot)?.end)
    }

    /// Evaluate a precomputed `MatchValue::AncestorCount` lookup.
    #[inline]
    pub(super) fn eval_ancestor_count(
        &self,
        slot: Count,
        kinds: &[KindBits],
    ) -> Result<Scalar<'static>, EvalReject> {
        let query_idx = self
            .anc_count_queries
            .iter()
            .position(|query| query.slot == slot && query.kinds.as_ref() == kinds)
            .ok_or(EvalReject::LibraryFault)?;
        self.anc_counts
            .iter()
            .find(|entry| entry.slot == slot && usize::from(entry.query_idx) == query_idx)
            .map(|entry| Scalar::Number(EvalInt(i64::from(entry.count))))
            .ok_or(EvalReject::LibraryFault)
    }

    /// Evaluate a materialized semantic `MatchProperty::Fact` lookup for `slot`.
    fn eval_fact_val(
        &self,
        slot: Count,
        fact_prop: SyntaxProperty,
    ) -> Result<Scalar<'a>, EvalReject> {
        let val = self.facts.lookup(slot, fact_prop)?;
        match val {
            SyntaxValue::Number(num) => Ok(Scalar::Number(EvalInt(i64::from(*num)))),
            SyntaxValue::FloatOrder { key, precision } => {
                Ok(Scalar::Float(EvalBytes(key.as_bytes()), precision))
            }
            SyntaxValue::Expression(expr_key) => Ok(Scalar::Expression(expr_key)),
            SyntaxValue::Absent
            | SyntaxValue::Text(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Items(_) => match FactBytes::from(val) {
                FactBytes::Bytes(bytes) => Ok(Scalar::Bytes(EvalBytes(bytes))),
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
            MatchProperty::File => Ok(Scalar::Bytes(EvalBytes(self.file.path.0.as_bytes()))),
            MatchProperty::FileModule => {
                Ok(Scalar::Bytes(EvalBytes(self.file.module.0.as_bytes())))
            }
            MatchProperty::FileExecutable => Ok(Scalar::Number(EvalInt(i64::from(
                self.file.executable == Flag::Raised,
            )))),
            MatchProperty::FileReadable => Ok(Scalar::Number(EvalInt(i64::from(
                self.file.readable == Flag::Raised,
            )))),
            MatchProperty::FileLines => Ok(Scalar::Number(count_to_eval_int(
                extent::logical_line_count_from_starts(self.source, self.line_starts),
            )?)),
            MatchProperty::Text => {
                let bound = lookup_slot(self.bindings, slot)?;
                Ok(Scalar::Bytes(EvalBytes(
                    slice_bytes(self.source, bound.start, bound.end)?.0,
                )))
            }
            MatchProperty::Op => {
                let bound = lookup_slot(self.bindings, slot)?;
                let span = self
                    .ops
                    .iter()
                    .find(|entry| entry.slot == bound.slot)
                    .ok_or(EvalReject::Undefined)?
                    .span;
                Ok(Scalar::Bytes(EvalBytes(
                    slice_bytes(self.source, span.start, span.end)?.0,
                )))
            }
            MatchProperty::FieldIndex => Ok(Scalar::Number(count_to_eval_int(
                lookup_slot(self.bindings, slot)?.field_index,
            )?)),
            MatchProperty::Start => Ok(Scalar::Number(EvalInt(i64::from(
                lookup_slot(self.bindings, slot)?.start.0,
            )))),
            MatchProperty::End => Ok(Scalar::Number(EvalInt(i64::from(
                lookup_slot(self.bindings, slot)?.end.0,
            )))),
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
                self.eval_fact_val(lookup_slot(self.bindings, slot)?.slot, fact_prop)
            }
        }
    }
}
