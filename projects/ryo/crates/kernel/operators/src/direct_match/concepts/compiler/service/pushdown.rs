//! Single-slot text/op predicate pushdown.

use super::super::types::{ByteSetChoice, ShapeSlotMut, WordList};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledRegex, OpSpellingFilter,
};
use crate::direct_match::schema::{CompiledCondition, CompiledShape};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::mem;

fn intersect_op_spellings(current: OpSpellingFilter, next: WordList) -> OpSpellingFilter {
    match current {
        OpSpellingFilter::Impossible => OpSpellingFilter::Impossible,
        OpSpellingFilter::Any if next.0.is_empty() => OpSpellingFilter::Impossible,
        OpSpellingFilter::Any => OpSpellingFilter::OneOf(next.0),
        OpSpellingFilter::OneOf(prev) => {
            let inter: Box<[Box<[u8]>]> = prev
                .into_vec()
                .into_iter()
                .filter(|b| next.0.contains(b))
                .collect();
            if inter.is_empty() {
                OpSpellingFilter::Impossible
            } else {
                OpSpellingFilter::OneOf(inter)
            }
        }
    }
}

fn try_push_one_text_op(s: &mut CompiledShape, cc: &CompiledCondition) -> Flag {
    let pushed = match (
        &cc.condition.left,
        cc.condition.comparison,
        &cc.condition.right,
    ) {
        (
            MatchValue::Read(_, MatchProperty::Text),
            Comparison::Equal,
            MatchValue::Bytes(w),
        ) => {
            classify::push_boxed(&mut s.source_one_of, Box::new([w.as_ref().as_bytes().into()]));
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Text),
            Comparison::In,
            MatchValue::ByteSet(ws),
        ) => {
            let set: Box<[Box<[u8]>]> = ws.iter().map(|w| w.as_ref().as_bytes().into()).collect();
            classify::push_boxed(&mut s.source_one_of, set);
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Text),
            Comparison::Unequal,
            MatchValue::Bytes(w),
        ) => {
            classify::push_boxed(&mut s.exclude_source_one_of, w.as_ref().as_bytes().into());
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Text),
            Comparison::NotIn,
            MatchValue::ByteSet(ws),
        ) => {
            let mut v = mem::take(&mut s.exclude_source_one_of).into_vec();
            v.extend(ws.iter().map(|w| w.as_ref().as_bytes().into()));
            s.exclude_source_one_of = v.into_boxed_slice();
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Text),
            Comparison::StartsWith,
            MatchValue::Bytes(w),
        ) => {
            classify::push_boxed(
                &mut s.matches,
                CompiledRegex::StartsWith(w.as_ref().as_bytes().into()),
            );
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Text),
            Comparison::NotStartsWith,
            MatchValue::Bytes(w),
        ) => {
            classify::push_boxed(
                &mut s.excludes,
                CompiledRegex::StartsWith(w.as_ref().as_bytes().into()),
            );
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Text),
            Comparison::EndsWith,
            MatchValue::Bytes(w),
        ) => {
            classify::push_boxed(
                &mut s.matches,
                CompiledRegex::EndsWith(w.as_ref().as_bytes().into()),
            );
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Text),
            Comparison::NotEndsWith,
            MatchValue::Bytes(w),
        ) => {
            classify::push_boxed(
                &mut s.excludes,
                CompiledRegex::EndsWith(w.as_ref().as_bytes().into()),
            );
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Op),
            Comparison::Equal | Comparison::In,
            rhs,
        ) => {
            let next = match (cc.condition.comparison, rhs) {
                (Comparison::Equal, MatchValue::Bytes(w)) => {
                    ByteSetChoice::Set(WordList(Box::new([w.as_ref().as_bytes().into()])))
                }
                (Comparison::In, MatchValue::ByteSet(ws)) => ByteSetChoice::Set(WordList(
                    ws.iter().map(|w| w.as_ref().as_bytes().into()).collect(),
                )),
                _ => ByteSetChoice::Absent,
            };
            if let ByteSetChoice::Set(next) = next {
                let prev = mem::replace(&mut s.op_spellings, OpSpellingFilter::Any);
                s.op_spellings = intersect_op_spellings(prev, next);
                true
            } else {
                false
            }
        }
        _ => false,
    };
    if pushed { Flag::Raised } else { Flag::Lowered }
}

pub(super) fn push_text_op_tests(
    root: &mut CompiledShape,
    conditions: &mut Vec<CompiledCondition>,
    col_slots: &BTreeSet<Count>,
) {
    let mut keep = Vec::with_capacity(conditions.len());
    for cc in conditions.drain(..) {
        let target_slot = match &cc.condition.left {
            MatchValue::Read(slot, MatchProperty::Text | MatchProperty::Op)
                if !col_slots.contains(slot) =>
            {
                Some(*slot)
            }
            _ => None,
        };
        let pushed = if let Some(slot) = target_slot
            && let ShapeSlotMut::Found(s) = classify::unique_exists_slot_mut(root, slot)
            && matches!(s.capture_pattern, CapturePattern::Whole)
        {
            try_push_one_text_op(s, &cc)
        } else {
            Flag::Lowered
        };
        if pushed == Flag::Lowered {
            keep.push(cc);
        }
    }
    *conditions = keep;
}
