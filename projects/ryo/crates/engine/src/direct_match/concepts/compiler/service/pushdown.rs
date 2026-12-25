//! Single-slot fact, text/op, and field-index predicate pushdown.

use super::{flag, is_col};
use crate::direct_match::schema::{
    ByteSet, CapturePattern, CompiledCondition, CompiledFactConst, CompiledFactTest,
    CompiledFieldIndexTest, CompiledOrGroup, CompiledRegex, CompiledShape, ConditionRegex,
    OpSpellingFilter,
};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{CaptureMode, Comparison, MatchProperty, MatchValue, Seal};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

const fn is_pushable_fact(p: SyntaxProperty) -> bool {
    (!is_col(p) || matches!(p, SyntaxProperty::BindingTarget))
        && !matches!(
            p,
            SyntaxProperty::FlowPath
                | SyntaxProperty::ExpressionKey
                | SyntaxProperty::NumericOrder
        )
}

const fn is_ord_cmp(cmp: Comparison) -> bool {
    matches!(
        cmp,
        Comparison::Equal
            | Comparison::Unequal
            | Comparison::Less
            | Comparison::AtMost
            | Comparison::Greater
            | Comparison::AtLeast
    )
}

pub(super) const fn flip_comparison(c: Comparison) -> Comparison {
    match c {
        Comparison::Less => Comparison::Greater,
        Comparison::AtMost => Comparison::AtLeast,
        Comparison::Greater => Comparison::Less,
        Comparison::AtLeast => Comparison::AtMost,
        other => other,
    }
}

pub(super) fn shape_binds_slot(s: &CompiledShape, slot: Count) -> bool {
    s.capture
        == if slot == Count(0) {
            CaptureMode::Project
        } else {
            CaptureMode::Operand(slot)
        }
}

fn count_slot_bindings(
    s: &CompiledShape,
    slot: Count,
    exists_only: bool,
    total: &mut usize,
    ok: &mut bool,
) {
    if shape_binds_slot(s, slot) {
        *total += 1;
        if !exists_only {
            *ok = false;
        }
    }
    for e in &s.edges {
        count_slot_bindings(
            &e.target,
            slot,
            exists_only && e.seal == Seal::Exists,
            total,
            ok,
        );
    }
}

fn find_exists_slot_mut(s: &mut CompiledShape, slot: Count) -> Option<&mut CompiledShape> {
    if shape_binds_slot(s, slot) {
        return Some(s);
    }
    for e in &mut s.edges {
        if e.seal == Seal::Exists
            && let Some(hit) = find_exists_slot_mut(&mut e.target, slot)
        {
            return Some(hit);
        }
    }
    None
}

fn unique_exists_slot_mut(root: &mut CompiledShape, slot: Count) -> Option<&mut CompiledShape> {
    let (mut total, mut ok) = (0_usize, true);
    count_slot_bindings(root, slot, true, &mut total, &mut ok);
    (total == 1 && ok)
        .then(|| find_exists_slot_mut(root, slot))
        .flatten()
}

fn push_boxed<T>(slot: &mut Box<[T]>, item: T) {
    let mut v = std::mem::take(slot).into_vec();
    v.push(item);
    *slot = v.into_boxed_slice();
}

pub(super) fn push_text_op_tests(
    root: &mut CompiledShape,
    conditions: &mut Vec<CompiledCondition>,
    col_slots: &BTreeSet<Count>,
) {
    let mut keep = Vec::with_capacity(conditions.len());
    for cc in conditions.drain(..) {
        let mut pushed = false;
        let target_slot = match &cc.condition.left {
            MatchValue::Read(slot, MatchProperty::Text | MatchProperty::Op)
                if !col_slots.contains(slot) =>
            {
                Some(*slot)
            }
            _ => None,
        };
        if let Some(slot) = target_slot
            && let Some(s) = unique_exists_slot_mut(root, slot)
            && matches!(s.capture_pattern, CapturePattern::Whole)
        {
            match (
                &cc.condition.left,
                cc.condition.comparison,
                &cc.condition.right,
            ) {
                (MatchValue::Read(_, MatchProperty::Text), Comparison::Equal, MatchValue::Bytes(w)) => {
                    push_boxed(&mut s.source_one_of, Box::new([w.as_ref().as_bytes().into()]));
                    pushed = true;
                }
                (MatchValue::Read(_, MatchProperty::Text), Comparison::In, MatchValue::ByteSet(ws)) => {
                    let set: ByteSet = ws.iter().map(|w| w.as_ref().as_bytes().into()).collect();
                    push_boxed(&mut s.source_one_of, set);
                    pushed = true;
                }
                (
                    MatchValue::Read(_, MatchProperty::Text),
                    Comparison::Unequal,
                    MatchValue::Bytes(w),
                ) => {
                    push_boxed(&mut s.exclude_source_one_of, w.as_ref().as_bytes().into());
                    pushed = true;
                }
                (
                    MatchValue::Read(_, MatchProperty::Text),
                    Comparison::NotIn,
                    MatchValue::ByteSet(ws),
                ) => {
                    let mut v = std::mem::take(&mut s.exclude_source_one_of).into_vec();
                    v.extend(ws.iter().map(|w| w.as_ref().as_bytes().into()));
                    s.exclude_source_one_of = v.into_boxed_slice();
                    pushed = true;
                }
                (
                    MatchValue::Read(_, MatchProperty::Text),
                    Comparison::StartsWith,
                    MatchValue::Bytes(w),
                ) => {
                    push_boxed(
                        &mut s.matches,
                        CompiledRegex::StartsWith(w.as_ref().as_bytes().into()),
                    );
                    pushed = true;
                }
                (
                    MatchValue::Read(_, MatchProperty::Text),
                    Comparison::NotStartsWith,
                    MatchValue::Bytes(w),
                ) => {
                    push_boxed(
                        &mut s.excludes,
                        CompiledRegex::StartsWith(w.as_ref().as_bytes().into()),
                    );
                    pushed = true;
                }
                (
                    MatchValue::Read(_, MatchProperty::Text),
                    Comparison::EndsWith,
                    MatchValue::Bytes(w),
                ) => {
                    push_boxed(
                        &mut s.matches,
                        CompiledRegex::EndsWith(w.as_ref().as_bytes().into()),
                    );
                    pushed = true;
                }
                (
                    MatchValue::Read(_, MatchProperty::Text),
                    Comparison::NotEndsWith,
                    MatchValue::Bytes(w),
                ) => {
                    push_boxed(
                        &mut s.excludes,
                        CompiledRegex::EndsWith(w.as_ref().as_bytes().into()),
                    );
                    pushed = true;
                }
                (
                    MatchValue::Read(_, MatchProperty::Op),
                    Comparison::Equal | Comparison::In,
                    rhs,
                ) => {
                    let next: Option<ByteSet> = match (cc.condition.comparison, rhs) {
                        (Comparison::Equal, MatchValue::Bytes(w)) => {
                            Some(Box::new([w.as_ref().as_bytes().into()]))
                        }
                        (Comparison::In, MatchValue::ByteSet(ws)) => {
                            Some(ws.iter().map(|w| w.as_ref().as_bytes().into()).collect())
                        }
                        _ => None,
                    };
                    if let Some(next) = next {
                        s.op_spellings =
                            match std::mem::replace(&mut s.op_spellings, OpSpellingFilter::Any) {
                                OpSpellingFilter::Impossible => OpSpellingFilter::Impossible,
                                OpSpellingFilter::Any if next.is_empty() => {
                                    OpSpellingFilter::Impossible
                                }
                                OpSpellingFilter::Any => OpSpellingFilter::OneOf(next),
                                OpSpellingFilter::OneOf(prev) => {
                                    let inter: ByteSet = prev
                                        .into_vec()
                                        .into_iter()
                                        .filter(|b| next.contains(b))
                                        .collect();
                                    if inter.is_empty() {
                                        OpSpellingFilter::Impossible
                                    } else {
                                        OpSpellingFilter::OneOf(inter)
                                    }
                                }
                            };
                        pushed = true;
                    }
                }
                _ => {}
            }
        }
        if !pushed {
            keep.push(cc);
        }
    }
    *conditions = keep;
}

pub(super) fn try_push_fact_test(root: &mut CompiledShape, cc: &CompiledCondition) -> Flag {
    if let Some((slot, operator, expected)) = extract_field_index_cmp(cc) {
        return flag(unique_exists_slot_mut(root, slot).is_some_and(|s| {
            push_boxed(&mut s.field_index_tests, CompiledFieldIndexTest { operator, expected });
            true
        }));
    }
    let Some((slot, property, operator, expected)) = extract_fact_const(cc) else {
        return Flag::Lowered;
    };
    flag(unique_exists_slot_mut(root, slot).is_some_and(|s| {
        push_boxed(&mut s.fact_tests, CompiledFactTest { property, operator, expected });
        true
    }))
}

pub(super) fn push_single_slot_or_groups(
    root: &mut CompiledShape,
    or_groups: &mut Vec<CompiledOrGroup>,
    col_slots: &BTreeSet<Count>,
) {
    let mut keep = Vec::with_capacity(or_groups.len());
    for g in or_groups.drain(..) {
        let mut target_slot: Option<Count> = None;
        let mut tests: Vec<CompiledFactTest> = Vec::with_capacity(g.0.len());
        let mut all_ok = !g.0.is_empty();
        for branch in &g.0 {
            let [cc] = branch.as_ref() else {
                all_ok = false;
                break;
            };
            if cc
                .reads
                .iter()
                .any(|r| r.property == SyntaxProperty::BindingTarget)
            {
                all_ok = false;
                break;
            }
            let Some((slot, property, operator, expected)) = extract_fact_const(cc) else {
                all_ok = false;
                break;
            };
            if col_slots.contains(&slot) || target_slot.is_some_and(|prev| prev != slot) {
                all_ok = false;
                break;
            }
            target_slot = Some(slot);
            tests.push(CompiledFactTest {
                property,
                operator,
                expected,
            });
        }
        let pushed = all_ok
            && target_slot.is_some_and(|slot| {
                unique_exists_slot_mut(root, slot).is_some_and(|s| {
                    push_boxed(&mut s.fact_or_tests, tests.into_boxed_slice());
                    true
                })
            });
        if !pushed {
            keep.push(g);
        }
    }
    *or_groups = keep;
}

fn extract_field_index_cmp(cc: &CompiledCondition) -> Option<(Count, Comparison, Count)> {
    match (
        &cc.condition.left,
        cc.condition.comparison,
        &cc.condition.right,
    ) {
        (MatchValue::Read(slot, MatchProperty::FieldIndex), cmp, MatchValue::Number(n))
            if is_ord_cmp(cmp) =>
        {
            usize::try_from(i64::from(*n))
                .ok()
                .map(|v| (*slot, cmp, Count(v)))
        }
        (MatchValue::Number(n), cmp, MatchValue::Read(slot, MatchProperty::FieldIndex))
            if is_ord_cmp(cmp) =>
        {
            usize::try_from(i64::from(*n))
                .ok()
                .map(|v| (*slot, flip_comparison(cmp), Count(v)))
        }
        _ => None,
    }
}

fn extract_fact_const(
    cc: &CompiledCondition,
) -> Option<(Count, SyntaxProperty, Comparison, CompiledFactConst)> {
    match (
        &cc.condition.left,
        cc.condition.comparison,
        &cc.condition.right,
    ) {
        (MatchValue::Read(slot, MatchProperty::Fact(prop)), cmp, MatchValue::Number(n))
            if is_pushable_fact(*prop) && is_ord_cmp(cmp) =>
        {
            Some((*slot, *prop, cmp, CompiledFactConst::Number(i64::from(*n))))
        }
        (MatchValue::Number(n), cmp, MatchValue::Read(slot, MatchProperty::Fact(prop)))
            if is_pushable_fact(*prop) && is_ord_cmp(cmp) =>
        {
            Some((
                *slot,
                *prop,
                flip_comparison(cmp),
                CompiledFactConst::Number(i64::from(*n)),
            ))
        }
        (MatchValue::Read(slot, MatchProperty::Fact(prop)), cmp, MatchValue::Bytes(b))
            if is_pushable_fact(*prop) && is_ord_cmp(cmp) =>
        {
            Some((
                *slot,
                *prop,
                cmp,
                CompiledFactConst::Bytes(b.as_ref().as_bytes().into()),
            ))
        }
        (MatchValue::Bytes(b), cmp, MatchValue::Read(slot, MatchProperty::Fact(prop)))
            if is_pushable_fact(*prop) && is_ord_cmp(cmp) =>
        {
            Some((
                *slot,
                *prop,
                flip_comparison(cmp),
                CompiledFactConst::Bytes(b.as_ref().as_bytes().into()),
            ))
        }
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            cmp @ (Comparison::In | Comparison::NotIn),
            MatchValue::ByteSet(bs),
        ) if is_pushable_fact(*prop) => Some((
            *slot,
            *prop,
            cmp,
            CompiledFactConst::ByteSet(bs.iter().map(|b| b.as_ref().as_bytes().into()).collect()),
        )),
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            cmp @ (Comparison::Matches | Comparison::Excludes),
            _,
        ) if is_pushable_fact(*prop) => {
            let ConditionRegex::Pattern(re) = &cc.regex else {
                return None;
            };
            Some((*slot, *prop, cmp, CompiledFactConst::Regex(re.clone())))
        }
        _ => None,
    }
}
