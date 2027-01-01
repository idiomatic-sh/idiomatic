//! Single-slot fact and field-index predicate extraction and OR-group pushdown.

use super::{classify, pushdown_facts_ci_words};
use crate::direct_match::concepts::compiler_shape::constants::{
    MAX_OR_GROUP_BRANCHES, MAX_OR_UNION_WORDS, RETAIN_CAP_MEDIUM,
};
use crate::direct_match::concepts::compiler_shape::schema::{
    BranchSlotPropKey, ByteSetChoice, ConstByteConstraint, ConstBytePayload, FactConstMatch,
    FieldIndexCmp, OrUnionPush, OrUnionScratch, SlotProp,
};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerBytes, CompilerStr, ShapeSlotMut, WordList,
};
use crate::direct_match::concepts::program_ir::schema::{CompiledShape, ConditionRegex, FactRead};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactConst, CompiledFactTest, CompiledFieldIndexTest, CompiledRegex,
    SlotTarget,
};
use crate::direct_match::schema::{CompiledCondition, CompiledOrGroup};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue};
use std::collections::BTreeSet;

/// Extracts a constant equality or `in` byte constraint on text or indexable string facts.
fn extract_const_byte_constraint(cond: &CompiledCondition) -> ConstByteConstraint<'_> {
    let (slot, prop, payload) = match (
        &cond.condition.left,
        cond.condition.comparison,
        &cond.condition.right,
    ) {
        (MatchValue::Read(slot, prop), Comparison::Equal, MatchValue::Bytes(bytes))
        | (MatchValue::Bytes(bytes), Comparison::Equal, MatchValue::Read(slot, prop)) => (
            *slot,
            *prop,
            ConstBytePayload::Single(CompilerBytes(bytes.as_ref().as_bytes())),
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
    let mut non_empty = true;
    match payload {
        ConstBytePayload::Single(bytes) => {
            if bytes.0.is_empty() {
                non_empty = false;
            }
        }
        ConstBytePayload::Set(items) => {
            for item in items {
                if item.as_ref().is_empty() {
                    non_empty = false;
                    break;
                }
            }
        }
    }
    if supported && non_empty {
        ConstByteConstraint::Found {
            target: SlotProp { slot, prop },
            payload,
        }
    } else {
        ConstByteConstraint::None
    }
}

/// Collects deduplicated candidate `(slot, prop)` pairs from the first branch of an OR-group.
pub(super) fn collect_or_candidates<'b>(
    scratch: &mut OrUnionScratch<'b>,
    first_branch: &'b [CompiledCondition],
    col_slots: &BTreeSet<Count>,
) {
    scratch.seen_candidates.clear();
    if scratch.seen_candidates.capacity() > RETAIN_CAP_MEDIUM {
        scratch.seen_candidates.shrink_to(RETAIN_CAP_MEDIUM);
    }
    scratch.candidates.clear();
    if scratch.candidates.capacity() > RETAIN_CAP_MEDIUM {
        scratch.candidates.shrink_to(RETAIN_CAP_MEDIUM);
    }
    scratch.branch_constraints.clear();
    if scratch.branch_constraints.capacity() > RETAIN_CAP_MEDIUM * 4 {
        scratch.branch_constraints.shrink_to(RETAIN_CAP_MEDIUM * 4);
    }
    for cond in first_branch {
        if let ConstByteConstraint::Found { target, payload } = extract_const_byte_constraint(cond)
            && !col_slots.contains(&target.slot)
            && scratch.seen_candidates.insert(target)
        {
            scratch.candidates.push(target);
            scratch.branch_constraints.extend([(
                BranchSlotPropKey {
                    branch_idx: Count(0),
                    target,
                },
                payload,
            )]);
        }
    }
}

/// Indexes the first constant byte constraint per candidate `(slot, prop)` in `branch`.
pub(super) fn index_or_branch<'b>(
    scratch: &mut OrUnionScratch<'b>,
    branch_idx: Count,
    branch: &'b [CompiledCondition],
) {
    for cond in branch {
        if let ConstByteConstraint::Found { target, payload } = extract_const_byte_constraint(cond)
        {
            let key = BranchSlotPropKey { branch_idx, target };
            if FxHashSet::contains(&scratch.seen_candidates, &target)
                && !scratch.branch_constraints.contains_key(&key)
            {
                scratch.branch_constraints.extend([(key, payload)]);
            }
        }
    }
}

/// Appends unique byte slices from `payload` into `scratch.union`.
pub(super) fn extend_unique_payload<'b>(
    scratch: &mut OrUnionScratch<'b>,
    payload: ConstBytePayload<'b>,
) {
    match payload {
        ConstBytePayload::Single(bytes) => {
            if scratch.seen_vals.insert(bytes) {
                scratch.union.push(bytes);
            }
        }
        ConstBytePayload::Set(items) => {
            for item in items {
                let bytes = CompilerBytes(item.as_ref().as_bytes());
                if scratch.seen_vals.insert(bytes) {
                    scratch.union.push(bytes);
                }
            }
        }
    }
}

/// Builds a bounded byte-set union across all branches for `cand`, if every branch constrains it.
pub(super) fn build_candidate_union(
    scratch: &mut OrUnionScratch<'_>,
    branch_count: Count,
    cand: SlotProp,
) -> ByteSetChoice {
    scratch.seen_vals.clear();
    if scratch.seen_vals.capacity() > RETAIN_CAP_MEDIUM {
        scratch.seen_vals.shrink_to(RETAIN_CAP_MEDIUM);
    }
    scratch.union.clear();
    if scratch.union.capacity() > RETAIN_CAP_MEDIUM {
        scratch.union.shrink_to(RETAIN_CAP_MEDIUM);
    }
    for branch_idx in 0..branch_count.0 {
        let key = BranchSlotPropKey {
            branch_idx: Count(branch_idx),
            target: cand,
        };
        let Some(&payload) = scratch.branch_constraints.get(&key) else {
            return ByteSetChoice::Absent;
        };
        extend_unique_payload(scratch, payload);
        if scratch.union.len() > MAX_OR_UNION_WORDS {
            return ByteSetChoice::Absent;
        }
    }
    if scratch.union.is_empty() {
        return ByteSetChoice::Absent;
    }
    let boxed: Box<[Box<[u8]>]> = scratch.union.iter().map(|bytes| bytes.0.into()).collect();
    ByteSetChoice::Set(WordList(boxed))
}

/// Deduces necessary single-slot byte-set unions for one disjunctive `or` group into `scratch.pending`.
pub(super) fn collect_group_unions<'b>(
    scratch: &mut OrUnionScratch<'b>,
    group: &'b CompiledOrGroup,
    col_slots: &BTreeSet<Count>,
) {
    if group.0.len() < 2 || group.0.len() > MAX_OR_GROUP_BRANCHES {
        return;
    }
    let Some(first_branch) = group.0.first() else {
        return;
    };
    collect_or_candidates(scratch, first_branch, col_slots);
    if scratch.candidates.is_empty() {
        return;
    }
    for (offset, branch) in group.0.iter().skip(1).enumerate() {
        index_or_branch(scratch, Count(offset + 1), branch);
    }
    let branch_count = Count(group.0.len());
    for idx in 0..scratch.candidates.len() {
        if let Some(&cand) = scratch.candidates.get(idx)
            && let ByteSetChoice::Set(words) = build_candidate_union(scratch, branch_count, cand)
        {
            scratch.pending.push(OrUnionPush {
                target: cand,
                words,
            });
        }
    }
}

/// Pushes one deduced necessary byte-set union onto `root` when its target slot is uniquely bound.
pub(super) fn apply_candidate_union(root: &mut CompiledShape, target: SlotProp, words: WordList) {
    if let ShapeSlotMut::Found(shape) = classify::unique_exists_slot_mut(root, target.slot)
        && matches!(shape.capture_pattern, CapturePattern::Whole)
    {
        match target.prop {
            MatchProperty::Text => {
                classify::push_boxed(&mut shape.source_one_of, words.0);
            }
            MatchProperty::Fact(fact_prop) => {
                classify::push_boxed(
                    &mut shape.fact_tests,
                    CompiledFactTest {
                        property: fact_prop,
                        operator: Comparison::In,
                        expected: CompiledFactConst::ByteSet(words.0),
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

/// Deduce sound necessary single-slot byte-set unions across disjunctive `or_groups`
/// (`(A1 & B1) | (A2 & B2) => A1 | A2`) so `DispatchTrie` and `literal_screen` index them
/// while keeping the exact `or_group` intact for full evaluation.
pub(super) fn push_or_group_necessary_unions(
    root: &mut CompiledShape,
    or_groups: &[CompiledOrGroup],
    col_slots: &BTreeSet<Count>,
) {
    if or_groups.is_empty() {
        return;
    }
    let mut scratch = OrUnionScratch {
        seen_candidates: FxHashSet::with_hasher(FxBuildHasher),
        candidates: Vec::new(),
        branch_constraints: FxHashMap::with_hasher(FxBuildHasher),
        seen_vals: FxHashSet::with_hasher(FxBuildHasher),
        union: Vec::new(),
        pending: Vec::with_capacity(or_groups.len()),
    };
    for group in or_groups {
        collect_group_unions(&mut scratch, group, col_slots);
    }
    for push in scratch.pending {
        apply_candidate_union(root, push.target, push.words);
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
    for read in reads {
        if read.property == SyntaxProperty::BindingTarget {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Pushes single-slot constant fact OR-groups directly into the target shape's `fact_or_tests`.
pub(super) fn push_single_slot_or_groups(
    root: &mut CompiledShape,
    mut or_groups: Vec<CompiledOrGroup>,
    col_slots: &BTreeSet<Count>,
) -> Vec<CompiledOrGroup> {
    if or_groups.is_empty() {
        return or_groups;
    }
    let mut tests = Vec::with_capacity(8);
    or_groups.retain(|group| {
        if group.0.is_empty() {
            return true;
        }
        let mut target_slot = SlotTarget::Absent;
        for branch in &group.0 {
            let [cond] = branch.as_ref() else {
                return true;
            };
            if reads_binding_target(&cond.reads) == Flag::Raised {
                return true;
            }
            let SlotTarget::Slot(slot) = eligible_fact_slot(cond) else {
                return true;
            };
            let slot_conflict = matches!(target_slot, SlotTarget::Slot(prev) if prev != slot);
            if col_slots.contains(&slot) || slot_conflict {
                return true;
            }
            target_slot = SlotTarget::Slot(slot);
        }
        let SlotTarget::Slot(slot) = target_slot else {
            return true;
        };
        let ShapeSlotMut::Found(shape) = classify::unique_exists_slot_mut(root, slot) else {
            return true;
        };
        tests.clear();
        let extracted = group.0.iter().try_for_each(|branch| {
            let [cond] = branch.as_ref() else {
                return Err(());
            };
            match extract_fact_const(cond) {
                FactConstMatch::Found {
                    property,
                    operator,
                    expected,
                    ..
                } => {
                    tests.push(CompiledFactTest {
                        property,
                        operator,
                        expected,
                    });
                    Ok(())
                }
                FactConstMatch::Absent => Err(()),
            }
        });
        if extracted.is_ok() {
            let boxed: Box<[CompiledFactTest]> = Box::from_iter(tests.drain(..));
            classify::push_boxed(&mut shape.fact_or_tests, boxed);
            false
        } else {
            true
        }
    });
    or_groups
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

/// Lowers a prefix/suffix fact comparison (`StartsWith`/`EndsWith` and negations) into a regex fact test.
fn extract_affix_fact_const(
    slot: Count,
    prop: SyntaxProperty,
    cmp: Comparison,
    bytes: CompilerStr<'_>,
) -> FactConstMatch {
    let raw: Box<[u8]> = bytes.0.as_bytes().into();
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

/// Returns the constrained slot if `cond` can be lowered as a single-slot constant/regex fact test.
fn eligible_fact_slot(cond: &CompiledCondition) -> SlotTarget {
    match (
        &cond.condition.left,
        cond.condition.comparison,
        &cond.condition.right,
    ) {
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            cmp,
            MatchValue::Number(_) | MatchValue::Bytes(_),
        )
        | (
            MatchValue::Number(_) | MatchValue::Bytes(_),
            cmp,
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
        ) if is_pushable_fact(*prop) == Flag::Raised && is_ord_cmp(cmp) == Flag::Raised => {
            SlotTarget::Slot(*slot)
        }
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            Comparison::In | Comparison::NotIn,
            MatchValue::ByteSet(_),
        )
        | (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            Comparison::StartsWith
            | Comparison::NotStartsWith
            | Comparison::EndsWith
            | Comparison::NotEndsWith,
            MatchValue::Bytes(_),
        ) if is_pushable_fact(*prop) == Flag::Raised => SlotTarget::Slot(*slot),
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            Comparison::Matches | Comparison::Excludes,
            _,
        ) if is_pushable_fact(*prop) == Flag::Raised
            && matches!(cond.regex, ConditionRegex::Pattern(_)) =>
        {
            SlotTarget::Slot(*slot)
        }
        (
            MatchValue::Lower(inner),
            Comparison::Equal | Comparison::Unequal,
            MatchValue::Bytes(bytes),
        )
        | (
            MatchValue::Bytes(bytes),
            Comparison::Equal | Comparison::Unequal,
            MatchValue::Lower(inner),
        ) if let MatchValue::Read(slot, MatchProperty::Fact(prop)) = inner.as_ref()
            && is_pushable_fact(*prop) == Flag::Raised
            && pushdown_facts_ci_words::is_ascii_no_upper(CompilerBytes(
                bytes.as_ref().as_bytes(),
            )) == Flag::Raised =>
        {
            SlotTarget::Slot(*slot)
        }
        (
            MatchValue::Lower(inner),
            Comparison::In | Comparison::NotIn,
            MatchValue::ByteSet(byte_set),
        ) if let MatchValue::Read(slot, MatchProperty::Fact(prop)) = inner.as_ref()
            && is_pushable_fact(*prop) == Flag::Raised
            && pushdown_facts_ci_words::byte_set_is_ascii_no_upper(byte_set.as_slice())
                == Flag::Raised =>
        {
            SlotTarget::Slot(*slot)
        }
        _ => SlotTarget::Absent,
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
            expected: CompiledFactConst::ByteSet(Box::from_iter(
                byte_set
                    .iter()
                    .map(|bytes| bytes.as_ref().as_bytes().into()),
            )),
        },
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            cmp @ (Comparison::StartsWith
            | Comparison::NotStartsWith
            | Comparison::EndsWith
            | Comparison::NotEndsWith),
            MatchValue::Bytes(bytes),
        ) if is_pushable_fact(*prop) == Flag::Raised => {
            extract_affix_fact_const(*slot, *prop, cmp, CompilerStr(bytes.as_ref()))
        }
        (
            MatchValue::Read(slot, MatchProperty::Fact(prop)),
            cmp @ (Comparison::Matches | Comparison::Excludes),
            _,
        ) if is_pushable_fact(*prop) == Flag::Raised => {
            pushdown_facts_ci_words::extract_regex_fact_const(*slot, *prop, cmp, &cond.regex)
        }
        _ => pushdown_facts_ci_words::extract_lower_fact_const(cond),
    }
}
