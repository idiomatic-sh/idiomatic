//! Single-slot fact and field-index predicate extraction and OR-group pushdown.

use super::super::types::{FactConstMatch, FieldIndexCmp, ShapeSlotMut};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledFieldIndexTest, SlotTarget,
};
use crate::direct_match::schema::{
    CompiledCondition, CompiledOrGroup, CompiledShape, ConditionRegex,
};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

const fn is_pushable_fact(p: SyntaxProperty) -> Flag {
    if (matches!(classify::is_col(p), Flag::Lowered)
        || matches!(p, SyntaxProperty::BindingTarget))
        && !matches!(p, SyntaxProperty::FlowPath | SyntaxProperty::ExpressionKey)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

const fn is_ord_cmp(cmp: Comparison) -> Flag {
    if matches!(
        cmp,
        Comparison::Equal
            | Comparison::Unequal
            | Comparison::Less
            | Comparison::AtMost
            | Comparison::Greater
            | Comparison::AtLeast
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn try_push_fact_test(root: &mut CompiledShape, cc: &CompiledCondition) -> Flag {
    if let FieldIndexCmp::Found {
        slot,
        operator,
        expected,
    } = extract_field_index_cmp(cc)
    {
        return match classify::unique_exists_slot_mut(root, slot) {
            ShapeSlotMut::Found(s) => {
                classify::push_boxed(
                    &mut s.field_index_tests,
                    CompiledFieldIndexTest { operator, expected },
                );
                Flag::Raised
            }
            ShapeSlotMut::Absent => Flag::Lowered,
        };
    }
    let FactConstMatch::Found {
        slot,
        property,
        operator,
        expected,
    } = extract_fact_const(cc)
    else {
        return Flag::Lowered;
    };
    match classify::unique_exists_slot_mut(root, slot) {
        ShapeSlotMut::Found(s) => {
            classify::push_boxed(
                &mut s.fact_tests,
                CompiledFactTest {
                    property,
                    operator,
                    expected,
                },
            );
            Flag::Raised
        }
        ShapeSlotMut::Absent => Flag::Lowered,
    }
}

pub(super) fn push_single_slot_or_groups(
    root: &mut CompiledShape,
    or_groups: &mut Vec<CompiledOrGroup>,
    col_slots: &BTreeSet<Count>,
) {
    let mut keep = Vec::with_capacity(or_groups.len());
    for g in or_groups.drain(..) {
        let mut target_slot = SlotTarget::Absent;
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
            let FactConstMatch::Found {
                slot,
                property,
                operator,
                expected,
            } = extract_fact_const(cc)
            else {
                all_ok = false;
                break;
            };
            let slot_conflict = matches!(target_slot, SlotTarget::Slot(prev) if prev != slot);
            if col_slots.contains(&slot) || slot_conflict {
                all_ok = false;
                break;
            }
            target_slot = SlotTarget::Slot(slot);
            tests.push(CompiledFactTest {
                property,
                operator,
                expected,
            });
        }
        let pushed = if all_ok
            && let SlotTarget::Slot(slot) = target_slot
            && let ShapeSlotMut::Found(s) = classify::unique_exists_slot_mut(root, slot)
        {
            classify::push_boxed(&mut s.fact_or_tests, tests.into_boxed_slice());
            true
        } else {
            false
        };
        if !pushed {
            keep.push(g);
        }
    }
    *or_groups = keep;
}

fn extract_field_index_cmp(cc: &CompiledCondition) -> FieldIndexCmp {
    match (
        &cc.condition.left,
        cc.condition.comparison,
        &cc.condition.right,
    ) {
        (MatchValue::Read(slot, MatchProperty::FieldIndex), cmp, MatchValue::Number(n))
            if is_ord_cmp(cmp) == Flag::Raised =>
        {
            match usize::try_from(i64::from(*n)) {
                Ok(v) => FieldIndexCmp::Found {
                    slot: *slot,
                    operator: cmp,
                    expected: Count(v),
                },
                Err(_) => FieldIndexCmp::Absent,
            }
        }
        (MatchValue::Number(n), cmp, MatchValue::Read(slot, MatchProperty::FieldIndex))
            if is_ord_cmp(cmp) == Flag::Raised =>
        {
            match usize::try_from(i64::from(*n)) {
                Ok(v) => FieldIndexCmp::Found {
                    slot: *slot,
                    operator: classify::flip_comparison(cmp),
                    expected: Count(v),
                },
                Err(_) => FieldIndexCmp::Absent,
            }
        }
        _ => FieldIndexCmp::Absent,
    }
}

fn extract_fact_const(cc: &CompiledCondition) -> FactConstMatch {
    match (
        &cc.condition.left,
        cc.condition.comparison,
        &cc.condition.right,
    ) {
        (MatchValue::Read(slot, MatchProperty::Fact(prop)), cmp, MatchValue::Number(n))
            if is_pushable_fact(*prop) == Flag::Raised && is_ord_cmp(cmp) == Flag::Raised =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: cmp,
                expected: CompiledFactConst::Number(i64::from(*n)),
            }
        }
        (MatchValue::Number(n), cmp, MatchValue::Read(slot, MatchProperty::Fact(prop)))
            if is_pushable_fact(*prop) == Flag::Raised && is_ord_cmp(cmp) == Flag::Raised =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: classify::flip_comparison(cmp),
                expected: CompiledFactConst::Number(i64::from(*n)),
            }
        }
        (MatchValue::Read(slot, MatchProperty::Fact(prop)), cmp, MatchValue::Bytes(b))
            if is_pushable_fact(*prop) == Flag::Raised && is_ord_cmp(cmp) == Flag::Raised =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: cmp,
                expected: CompiledFactConst::Bytes(b.as_ref().as_bytes().into()),
            }
        }
        (MatchValue::Bytes(b), cmp, MatchValue::Read(slot, MatchProperty::Fact(prop)))
            if is_pushable_fact(*prop) == Flag::Raised && is_ord_cmp(cmp) == Flag::Raised =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: classify::flip_comparison(cmp),
                expected: CompiledFactConst::Bytes(b.as_ref().as_bytes().into()),
            }
        }
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            cmp @ (Comparison::In | Comparison::NotIn),
            MatchValue::ByteSet(bs),
        ) if is_pushable_fact(*prop) == Flag::Raised => FactConstMatch::Found {
            slot: *slot,
            property: *prop,
            operator: cmp,
            expected: CompiledFactConst::ByteSet(
                bs.iter().map(|b| b.as_ref().as_bytes().into()).collect(),
            ),
        },
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            cmp @ (Comparison::Matches | Comparison::Excludes),
            _,
        ) if is_pushable_fact(*prop) == Flag::Raised => {
            let ConditionRegex::Pattern(re) = &cc.regex else {
                return FactConstMatch::Absent;
            };
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: cmp,
                expected: CompiledFactConst::Regex(re.clone()),
            }
        }
        _ => FactConstMatch::Absent,
    }
}
