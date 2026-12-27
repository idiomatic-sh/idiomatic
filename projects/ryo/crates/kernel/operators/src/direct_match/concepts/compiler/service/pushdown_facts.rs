//! Single-slot fact and field-index predicate extraction and OR-group pushdown.

/// Anchored case-insensitive ASCII word extraction for regex fact pushdown.
mod ci_words;

use self::ci_words::{AnchoredCiWords, extract_anchored_ci_words};
use super::super::types::local::{FactConstMatch, FieldIndexCmp, ShapeSlotMut};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactConst, CompiledFactTest, CompiledFieldIndexTest, CompiledRegex,
    SlotTarget,
};
use crate::direct_match::schema::internal::{CompiledShape, ConditionRegex, FactRead};
use crate::direct_match::schema::{CompiledCondition, CompiledOrGroup};
use rustc_hash::FxHashSet;
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

/// Borrowed byte-literal payload extracted from an OR-group branch condition.
#[derive(Clone, Copy)]
enum ConstBytePayload<'a> {
    /// Single constant byte slice from an equality condition.
    Single(&'a [u8]),
    /// Non-empty set of constant strings from an `in` condition.
    Set(&'a [WordText]),
}

/// Constant byte equality or membership constraint extracted from an OR-group branch condition.
enum ConstByteConstraint<'a> {
    /// Condition does not yield a pushable non-empty byte-set constraint.
    None,
    /// Extracted slot, property, and candidate byte values.
    Found {
        /// Capture slot constrained by the condition.
        slot: Count,
        /// Property constrained by the condition.
        prop: MatchProperty,
        /// Non-empty byte literals allowed by the condition.
        payload: ConstBytePayload<'a>,
    },
}

/// Extracts a constant equality or `in` byte constraint on text or indexable string facts.
fn extract_const_byte_eq_or_in(cond: &CompiledCondition) -> ConstByteConstraint<'_> {
    let (slot, prop, payload) = match (
        &cond.condition.left,
        cond.condition.comparison,
        &cond.condition.right,
    ) {
        (MatchValue::Read(slot, prop), Comparison::Equal, MatchValue::Bytes(bytes))
        | (MatchValue::Bytes(bytes), Comparison::Equal, MatchValue::Read(slot, prop)) => (
            *slot,
            *prop,
            ConstBytePayload::Single(bytes.as_ref().as_bytes()),
        ),
        (MatchValue::Read(slot, prop), Comparison::In, MatchValue::ByteSet(byte_set))
            if !byte_set.is_empty() =>
        {
            (*slot, *prop, ConstBytePayload::Set(byte_set.as_slice()))
        }
        _ => return ConstByteConstraint::None,
    };
    let supported = matches!(
        prop,
        MatchProperty::Text
            | MatchProperty::Fact(
                SyntaxProperty::StaticName
                    | SyntaxProperty::QualifiedName
                    | SyntaxProperty::BindingKind
                    | SyntaxProperty::BindingState
                    | SyntaxProperty::BindingAccess
                    | SyntaxProperty::BindingTarget
            )
    );
    let non_empty = match payload {
        ConstBytePayload::Single(bytes) => !bytes.is_empty(),
        ConstBytePayload::Set(items) => items.iter().all(|item| !item.as_ref().is_empty()),
    };
    if supported && non_empty {
        ConstByteConstraint::Found {
            slot,
            prop,
            payload,
        }
    } else {
        ConstByteConstraint::None
    }
}

/// Collects deduplicated candidate `(slot, prop)` pairs from the first branch of an OR-group.
fn collect_branch_candidates(
    first_branch: &[CompiledCondition],
    col_slots: &BTreeSet<Count>,
    seen: &mut FxHashSet<(Count, MatchProperty)>,
    out: &mut Vec<(Count, MatchProperty)>,
) {
    seen.clear();
    out.clear();
    for cond in first_branch {
        if let ConstByteConstraint::Found { slot, prop, .. } = extract_const_byte_eq_or_in(cond)
            && !col_slots.contains(&slot)
            && seen.insert((slot, prop))
        {
            out.push((slot, prop));
        }
    }
}

/// Optional borrowed byte payload found in a branch for a specific `(slot, prop)`.
enum BranchPayload<'a> {
    /// Branch did not constrain `(slot, prop)`.
    Absent,
    /// First matching constant byte constraint in the branch.
    Found(ConstBytePayload<'a>),
}

/// Finds the first constant byte constraint for `(slot, prop)` inside `branch`.
fn find_branch_constraint(
    branch: &[CompiledCondition],
    slot: Count,
    prop: MatchProperty,
) -> BranchPayload<'_> {
    for cond in branch {
        if let ConstByteConstraint::Found {
            slot: found_slot,
            prop: found_prop,
            payload,
        } = extract_const_byte_eq_or_in(cond)
            && found_slot == slot
            && found_prop == prop
        {
            return BranchPayload::Found(payload);
        }
    }
    BranchPayload::Absent
}

/// Appends unique byte slices from `payload` into `union` using `seen` for O(1) deduplication.
fn extend_unique_payload<'a>(
    payload: ConstBytePayload<'a>,
    seen: &mut FxHashSet<&'a [u8]>,
    union: &mut Vec<&'a [u8]>,
) {
    match payload {
        ConstBytePayload::Single(bytes) => {
            if seen.insert(bytes) {
                union.push(bytes);
            }
        }
        ConstBytePayload::Set(items) => {
            for item in items {
                let bytes = item.as_ref().as_bytes();
                if seen.insert(bytes) {
                    union.push(bytes);
                }
            }
        }
    }
}

/// Attempts to push one candidate `(slot, prop)` union across all branches of a group onto `root`.
fn try_push_candidate_union<'a>(
    root: &mut CompiledShape,
    branches: &'a [Box<[CompiledCondition]>],
    slot: Count,
    prop: MatchProperty,
    seen_vals: &mut FxHashSet<&'a [u8]>,
    union: &mut Vec<&'a [u8]>,
) {
    seen_vals.clear();
    union.clear();
    for branch in branches {
        let BranchPayload::Found(payload) = find_branch_constraint(branch, slot, prop) else {
            return;
        };
        extend_unique_payload(payload, seen_vals, union);
        if union.len() > 64 {
            return;
        }
    }
    if union.is_empty() {
        return;
    }
    if let ShapeSlotMut::Found(shape) = classify::unique_exists_slot_mut(root, slot)
        && matches!(shape.capture_pattern, CapturePattern::Whole)
    {
        let boxed: Box<[Box<[u8]>]> = union.iter().map(|&bytes| bytes.into()).collect();
        match prop {
            MatchProperty::Text => {
                classify::push_boxed(&mut shape.source_one_of, boxed);
            }
            MatchProperty::Fact(fact_prop) => {
                classify::push_boxed(
                    &mut shape.fact_tests,
                    CompiledFactTest {
                        property: fact_prop,
                        operator: Comparison::In,
                        expected: CompiledFactConst::ByteSet(boxed),
                    },
                );
            }
            MatchProperty::File
            | MatchProperty::FileLines
            | MatchProperty::FileExecutable
            | MatchProperty::FileModule
            | MatchProperty::FileReadable
            | MatchProperty::Op
            | MatchProperty::FieldIndex
            | MatchProperty::Start
            | MatchProperty::End
            | MatchProperty::Line
            | MatchProperty::EndLine
            | MatchProperty::Column => {}
        }
    }
}

/// Deduces necessary single-slot byte-set unions for one disjunctive `or` group.
fn push_group_necessary_unions<'a>(
    root: &mut CompiledShape,
    group: &'a CompiledOrGroup,
    col_slots: &BTreeSet<Count>,
    seen_candidates: &mut FxHashSet<(Count, MatchProperty)>,
    candidates: &mut Vec<(Count, MatchProperty)>,
    seen_vals: &mut FxHashSet<&'a [u8]>,
    union: &mut Vec<&'a [u8]>,
) {
    if group.0.len() < 2 || group.0.len() > 16 {
        return;
    }
    let Some(first_branch) = group.0.first() else {
        return;
    };
    collect_branch_candidates(first_branch, col_slots, seen_candidates, candidates);
    for &(slot, prop) in candidates.iter() {
        try_push_candidate_union(root, &group.0, slot, prop, seen_vals, union);
    }
}

/// Deduce sound necessary single-slot byte-set unions across disjunctive `or_groups`
/// (`(A1 & B1) | (A2 & B2) => A1 | A2`) so `DispatchTrie` and `literal_screen` index them
/// while keeping the exact `or_group` intact for full evaluation.
pub(super) fn push_or_group_necessary_unions(
    root: &mut CompiledShape,
    or_groups: &[CompiledOrGroup],
    col_slots: &BTreeSet<Count>,
) {
    let mut seen_candidates = FxHashSet::default();
    let mut candidates = Vec::new();
    let mut seen_vals = FxHashSet::default();
    let mut union = Vec::new();
    for group in or_groups {
        push_group_necessary_unions(
            root,
            group,
            col_slots,
            &mut seen_candidates,
            &mut candidates,
            &mut seen_vals,
            &mut union,
        );
    }
}

/// Returns [`Flag::Raised`] if `prop` can be evaluated inline as a pushed shape fact test.
const fn is_pushable_fact(prop: SyntaxProperty) -> Flag {
    if (matches!(classify::is_col(prop), Flag::Lowered)
        || matches!(prop, SyntaxProperty::BindingTarget))
        && !matches!(
            prop,
            SyntaxProperty::FlowPath | SyntaxProperty::ExpressionKey
        )
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns [`Flag::Raised`] if `cmp` is a scalar ordering or equality comparison.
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

/// Attempts to push a single field-index or constant syntax-fact test onto `root`.
pub(super) fn try_push_fact_test(root: &mut CompiledShape, cond: &CompiledCondition) -> Flag {
    if let FieldIndexCmp::Found {
        slot,
        operator,
        expected,
    } = extract_field_index_cmp(cond)
    {
        return match classify::unique_exists_slot_mut(root, slot) {
            ShapeSlotMut::Found(shape) => {
                classify::push_boxed(
                    &mut shape.field_index_tests,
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
    } = extract_fact_const(cond)
    else {
        return Flag::Lowered;
    };
    match classify::unique_exists_slot_mut(root, slot) {
        ShapeSlotMut::Found(shape) => {
            classify::push_boxed(
                &mut shape.fact_tests,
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

/// Returns [`Flag::Raised`] if any read in `reads` accesses `SyntaxProperty::BindingTarget`.
fn reads_binding_target(reads: &[FactRead]) -> Flag {
    if reads
        .iter()
        .any(|read| read.property == SyntaxProperty::BindingTarget)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Result of extracting a pushable single-slot fact disjunction from an OR-group.
enum SingleSlotOrExtract {
    /// Group cannot be pushed into a single shape's `fact_or_tests`.
    Absent,
    /// Target capture slot and extracted disjunction of constant fact tests.
    Found {
        /// Target capture slot.
        slot: Count,
        /// Constant fact tests forming the disjunction.
        tests: Box<[CompiledFactTest]>,
    },
}

/// Extracts a pushable single-slot fact disjunction from `group`, if eligible.
fn extract_single_slot_or_tests(
    group: &CompiledOrGroup,
    col_slots: &BTreeSet<Count>,
) -> SingleSlotOrExtract {
    if group.0.is_empty() {
        return SingleSlotOrExtract::Absent;
    }
    let mut target_slot = SlotTarget::Absent;
    let mut tests = Vec::with_capacity(group.0.len());
    for branch in &group.0 {
        let [cond] = branch.as_ref() else {
            return SingleSlotOrExtract::Absent;
        };
        if reads_binding_target(&cond.reads) == Flag::Raised {
            return SingleSlotOrExtract::Absent;
        }
        let FactConstMatch::Found {
            slot,
            property,
            operator,
            expected,
        } = extract_fact_const(cond)
        else {
            return SingleSlotOrExtract::Absent;
        };
        let slot_conflict = matches!(target_slot, SlotTarget::Slot(prev) if prev != slot);
        if col_slots.contains(&slot) || slot_conflict {
            return SingleSlotOrExtract::Absent;
        }
        target_slot = SlotTarget::Slot(slot);
        tests.push(CompiledFactTest {
            property,
            operator,
            expected,
        });
    }
    match target_slot {
        SlotTarget::Slot(slot) => SingleSlotOrExtract::Found {
            slot,
            tests: tests.into_boxed_slice(),
        },
        SlotTarget::Absent => SingleSlotOrExtract::Absent,
    }
}

/// Pushes single-slot constant fact OR-groups directly into the target shape's `fact_or_tests`.
pub(super) fn push_single_slot_or_groups(
    root: &mut CompiledShape,
    or_groups: &mut Vec<CompiledOrGroup>,
    col_slots: &BTreeSet<Count>,
) {
    let mut keep = Vec::with_capacity(or_groups.len());
    for group in or_groups.drain(..) {
        if let SingleSlotOrExtract::Found { slot, tests } =
            extract_single_slot_or_tests(&group, col_slots)
            && let ShapeSlotMut::Found(shape) = classify::unique_exists_slot_mut(root, slot)
        {
            classify::push_boxed(&mut shape.fact_or_tests, tests);
        } else {
            keep.push(group);
        }
    }
    *or_groups = keep;
}

/// Extracts a pushable constant comparison against `MatchProperty::FieldIndex`.
fn extract_field_index_cmp(cond: &CompiledCondition) -> FieldIndexCmp {
    match (
        &cond.condition.left,
        cond.condition.comparison,
        &cond.condition.right,
    ) {
        (MatchValue::Read(slot, MatchProperty::FieldIndex), cmp, MatchValue::Number(num))
            if is_ord_cmp(cmp) == Flag::Raised =>
        {
            match usize::try_from(i64::from(*num)) {
                Ok(expected) => FieldIndexCmp::Found {
                    slot: *slot,
                    operator: cmp,
                    expected: Count(expected),
                },
                Err(_) => FieldIndexCmp::Absent,
            }
        }
        (MatchValue::Number(num), cmp, MatchValue::Read(slot, MatchProperty::FieldIndex))
            if is_ord_cmp(cmp) == Flag::Raised =>
        {
            match usize::try_from(i64::from(*num)) {
                Ok(expected) => FieldIndexCmp::Found {
                    slot: *slot,
                    operator: classify::flip_comparison(cmp),
                    expected: Count(expected),
                },
                Err(_) => FieldIndexCmp::Absent,
            }
        }
        _ => FieldIndexCmp::Absent,
    }
}

/// Extracts a case-insensitive ASCII fact test from `Lower(Read(slot, Fact(prop)))`.
fn extract_lower_fact_const(cond: &CompiledCondition) -> FactConstMatch {
    match (
        &cond.condition.left,
        cond.condition.comparison,
        &cond.condition.right,
    ) {
        (
            MatchValue::Lower(inner),
            cmp @ (Comparison::Equal | Comparison::Unequal),
            MatchValue::Bytes(bytes),
        )
        | (
            MatchValue::Bytes(bytes),
            cmp @ (Comparison::Equal | Comparison::Unequal),
            MatchValue::Lower(inner),
        ) if let MatchValue::Read(slot, MatchProperty::Fact(prop)) = inner.as_ref()
            && is_pushable_fact(*prop) == Flag::Raised
            && bytes.as_ref().is_ascii()
            && !bytes.as_ref().bytes().any(|ch| ch.is_ascii_uppercase()) =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: cmp,
                expected: CompiledFactConst::BytesCi(bytes.as_ref().as_bytes().into()),
            }
        }
        (
            MatchValue::Lower(inner),
            cmp @ (Comparison::In | Comparison::NotIn),
            MatchValue::ByteSet(byte_set),
        ) if let MatchValue::Read(slot, MatchProperty::Fact(prop)) = inner.as_ref()
            && is_pushable_fact(*prop) == Flag::Raised
            && byte_set.iter().all(|bytes| {
                let raw = bytes.as_ref().as_bytes();
                let mut ok = true;
                for &ch in raw {
                    if !ch.is_ascii() || ch.is_ascii_uppercase() {
                        ok = false;
                        break;
                    }
                }
                ok
            }) =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: cmp,
                expected: CompiledFactConst::ByteSetCi(
                    byte_set
                        .iter()
                        .map(|bytes| bytes.as_ref().as_bytes().into())
                        .collect(),
                ),
            }
        }
        _ => FactConstMatch::Absent,
    }
}

/// Extracts a regex fact comparison, simplifying exact-word regexes into `Equal`, `In`, or `BytesCi`.
fn extract_regex_fact_const(
    slot: Count,
    prop: SyntaxProperty,
    cmp: Comparison,
    regex: &ConditionRegex,
) -> FactConstMatch {
    let ConditionRegex::Pattern(re) = regex else {
        return FactConstMatch::Absent;
    };
    if cmp == Comparison::Matches
        && let CompiledRegex::ExactOneOf(words) = re.as_ref()
    {
        if let [single] = words.as_ref() {
            return FactConstMatch::Found {
                slot,
                property: prop,
                operator: Comparison::Equal,
                expected: CompiledFactConst::Bytes(single.clone()),
            };
        }
        if !words.is_empty() {
            return FactConstMatch::Found {
                slot,
                property: prop,
                operator: Comparison::In,
                expected: CompiledFactConst::ByteSet(words.clone()),
            };
        }
    }
    if let CompiledRegex::Full(data) = re.as_ref()
        && let AnchoredCiWords::Words(words) = extract_anchored_ci_words(data.regex.as_str())
    {
        if let [single] = words.as_slice() {
            return FactConstMatch::Found {
                slot,
                property: prop,
                operator: if cmp == Comparison::Matches {
                    Comparison::Equal
                } else {
                    Comparison::Unequal
                },
                expected: CompiledFactConst::BytesCi(single.clone()),
            };
        }
        return FactConstMatch::Found {
            slot,
            property: prop,
            operator: if cmp == Comparison::Matches {
                Comparison::In
            } else {
                Comparison::NotIn
            },
            expected: CompiledFactConst::ByteSetCi(words.into_boxed_slice()),
        };
    }
    FactConstMatch::Found {
        slot,
        property: prop,
        operator: cmp,
        expected: CompiledFactConst::Regex(re.clone()),
    }
}

/// Lowers a prefix/suffix fact comparison (`StartsWith`/`EndsWith` and negations) into a regex fact test.
fn extract_affix_fact_const(
    slot: Count,
    prop: SyntaxProperty,
    cmp: Comparison,
    bytes: &str,
) -> FactConstMatch {
    let raw: Box<[u8]> = bytes.as_bytes().into();
    let (operator, compiled) = match cmp {
        Comparison::StartsWith => (Comparison::Matches, CompiledRegex::StartsWith(raw)),
        Comparison::NotStartsWith => (Comparison::Excludes, CompiledRegex::StartsWith(raw)),
        Comparison::EndsWith => (Comparison::Matches, CompiledRegex::EndsWith(raw)),
        Comparison::NotEndsWith => (Comparison::Excludes, CompiledRegex::EndsWith(raw)),
        Comparison::Equal
        | Comparison::Unequal
        | Comparison::Less
        | Comparison::AtMost
        | Comparison::Greater
        | Comparison::AtLeast
        | Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::Glob
        | Comparison::NotGlob => return FactConstMatch::Absent,
    };
    FactConstMatch::Found {
        slot,
        property: prop,
        operator,
        expected: CompiledFactConst::Regex(Box::new(compiled)),
    }
}

/// Extracts a pushable constant or regex comparison against a single slot's syntax fact.
fn extract_fact_const(cond: &CompiledCondition) -> FactConstMatch {
    match (
        &cond.condition.left,
        cond.condition.comparison,
        &cond.condition.right,
    ) {
        (MatchValue::Read(slot, MatchProperty::Fact(prop)), cmp, MatchValue::Number(num))
            if is_pushable_fact(*prop) == Flag::Raised && is_ord_cmp(cmp) == Flag::Raised =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: cmp,
                expected: CompiledFactConst::Number(i64::from(*num)),
            }
        }
        (MatchValue::Number(num), cmp, MatchValue::Read(slot, MatchProperty::Fact(prop)))
            if is_pushable_fact(*prop) == Flag::Raised && is_ord_cmp(cmp) == Flag::Raised =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: classify::flip_comparison(cmp),
                expected: CompiledFactConst::Number(i64::from(*num)),
            }
        }
        (MatchValue::Read(slot, MatchProperty::Fact(prop)), cmp, MatchValue::Bytes(bytes))
            if is_pushable_fact(*prop) == Flag::Raised && is_ord_cmp(cmp) == Flag::Raised =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: cmp,
                expected: CompiledFactConst::Bytes(bytes.as_ref().as_bytes().into()),
            }
        }
        (MatchValue::Bytes(bytes), cmp, MatchValue::Read(slot, MatchProperty::Fact(prop)))
            if is_pushable_fact(*prop) == Flag::Raised && is_ord_cmp(cmp) == Flag::Raised =>
        {
            FactConstMatch::Found {
                slot: *slot,
                property: *prop,
                operator: classify::flip_comparison(cmp),
                expected: CompiledFactConst::Bytes(bytes.as_ref().as_bytes().into()),
            }
        }
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            cmp @ (Comparison::In | Comparison::NotIn),
            MatchValue::ByteSet(byte_set),
        ) if is_pushable_fact(*prop) == Flag::Raised => FactConstMatch::Found {
            slot: *slot,
            property: *prop,
            operator: cmp,
            expected: CompiledFactConst::ByteSet(
                byte_set
                    .iter()
                    .map(|bytes| bytes.as_ref().as_bytes().into())
                    .collect(),
            ),
        },
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            cmp @ (Comparison::StartsWith
            | Comparison::NotStartsWith
            | Comparison::EndsWith
            | Comparison::NotEndsWith),
            MatchValue::Bytes(bytes),
        ) if is_pushable_fact(*prop) == Flag::Raised => {
            extract_affix_fact_const(*slot, *prop, cmp, bytes.as_ref())
        }
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            cmp @ (Comparison::Matches | Comparison::Excludes),
            _,
        ) if is_pushable_fact(*prop) == Flag::Raised => {
            extract_regex_fact_const(*slot, *prop, cmp, &cond.regex)
        }
        _ => extract_lower_fact_const(cond),
    }
}
