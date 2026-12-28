//! Single-slot fact and field-index predicate extraction and OR-group pushdown.

/// Anchored case-insensitive ASCII word extraction for regex fact pushdown.
mod ci_words;

use self::ci_words::{
    byte_set_is_ascii_no_upper, extract_lower_fact_const, extract_regex_fact_const,
    is_ascii_no_upper,
};
use super::super::types::local::{FactConstMatch, FieldIndexCmp, ShapeSlotMut, WordList};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledFactConst, CompiledFactTest, CompiledFieldIndexTest, CompiledRegex,
    SlotTarget,
};
use crate::direct_match::schema::internal::{CompiledShape, ConditionRegex, FactRead};
use crate::direct_match::schema::{CompiledCondition, CompiledOrGroup};
use rustc_hash::{FxHashMap, FxHashSet};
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

impl<'a> ConstByteConstraint<'a> {
    /// Extracts a constant equality or `in` byte constraint on text or indexable string facts.
    fn from_condition(cond: &'a CompiledCondition) -> Self {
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
            _ => return Self::None,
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
                if bytes.is_empty() {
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
            Self::Found {
                slot,
                prop,
                payload,
            }
        } else {
            Self::None
        }
    }
}

/// Stateful scratch workspace for pushing necessary OR-group byte-set unions onto a root shape.
struct OrUnionPusher<'a, 'b> {
    /// Root shape mutated with pushed necessary unions.
    root: &'a mut CompiledShape,
    /// Collection-expanded slots excluded from pushdown.
    col_slots: &'a BTreeSet<Count>,
    /// Deduplication set for `(slot, prop)` candidates in the current group.
    seen_candidates: FxHashSet<(Count, MatchProperty)>,
    /// Candidate `(slot, prop)` pairs extracted from the first branch.
    candidates: Vec<(Count, MatchProperty)>,
    /// First constant byte constraint per `(branch_idx, slot, prop)` in the current group.
    branch_constraints: FxHashMap<(usize, Count, MatchProperty), ConstBytePayload<'b>>,
    /// Deduplication set for union byte slices in the current candidate.
    seen_vals: FxHashSet<&'b [u8]>,
    /// Accumulated union byte slices for the current candidate.
    union: Vec<&'b [u8]>,
}

impl<'a, 'b> OrUnionPusher<'a, 'b> {
    /// Creates an OR-union pusher with reusable scratch collections.
    fn new(root: &'a mut CompiledShape, col_slots: &'a BTreeSet<Count>) -> Self {
        Self {
            root,
            col_slots,
            seen_candidates: FxHashSet::default(),
            candidates: Vec::new(),
            branch_constraints: FxHashMap::default(),
            seen_vals: FxHashSet::default(),
            union: Vec::new(),
        }
    }

    /// Collects deduplicated candidate `(slot, prop)` pairs from the first branch of an OR-group.
    fn collect_candidates(&mut self, first_branch: &'b [CompiledCondition]) {
        const RETAIN_CAP: usize = 64;
        self.seen_candidates.clear();
        if self.seen_candidates.capacity() > RETAIN_CAP {
            self.seen_candidates.shrink_to(RETAIN_CAP);
        }
        self.candidates.clear();
        if self.candidates.capacity() > RETAIN_CAP {
            self.candidates.shrink_to(RETAIN_CAP);
        }
        self.branch_constraints.clear();
        if self.branch_constraints.capacity() > RETAIN_CAP * 4 {
            self.branch_constraints.shrink_to(RETAIN_CAP * 4);
        }
        for cond in first_branch {
            if let ConstByteConstraint::Found {
                slot,
                prop,
                payload,
            } = ConstByteConstraint::from_condition(cond)
                && !self.col_slots.contains(&slot)
                && self.seen_candidates.insert((slot, prop))
            {
                self.candidates.push((slot, prop));
                self.branch_constraints.extend([((0, slot, prop), payload)]);
            }
        }
    }

    /// Indexes the first constant byte constraint per candidate `(slot, prop)` in `branch`.
    fn index_branch(&mut self, branch_idx: usize, branch: &'b [CompiledCondition]) {
        for cond in branch {
            if let ConstByteConstraint::Found {
                slot,
                prop,
                payload,
            } = ConstByteConstraint::from_condition(cond)
                && self.seen_candidates.contains(&(slot, prop))
                && !self
                    .branch_constraints
                    .contains_key(&(branch_idx, slot, prop))
            {
                self.branch_constraints
                    .extend([((branch_idx, slot, prop), payload)]);
            }
        }
    }

    /// Appends unique byte slices from `payload` into `self.union`.
    fn extend_unique_payload(&mut self, payload: ConstBytePayload<'b>) {
        match payload {
            ConstBytePayload::Single(bytes) => {
                if self.seen_vals.insert(bytes) {
                    self.union.push(bytes);
                }
            }
            ConstBytePayload::Set(items) => {
                for item in items {
                    let bytes = item.as_ref().as_bytes();
                    if self.seen_vals.insert(bytes) {
                        self.union.push(bytes);
                    }
                }
            }
        }
    }

    /// Attempts to push one candidate `(slot, prop)` union across all branches onto `self.root`.
    fn push_candidate_union(&mut self, branch_count: usize, slot: Count, prop: MatchProperty) {
        const RETAIN_CAP: usize = 64;
        self.seen_vals.clear();
        if self.seen_vals.capacity() > RETAIN_CAP {
            self.seen_vals.shrink_to(RETAIN_CAP);
        }
        self.union.clear();
        if self.union.capacity() > RETAIN_CAP {
            self.union.shrink_to(RETAIN_CAP);
        }
        for branch_idx in 0..branch_count {
            let Some(&payload) = self.branch_constraints.get(&(branch_idx, slot, prop)) else {
                return;
            };
            self.extend_unique_payload(payload);
            if self.union.len() > 64 {
                return;
            }
        }
        if self.union.is_empty() {
            return;
        }
        if let ShapeSlotMut::Found(shape) = classify::unique_exists_slot_mut(self.root, slot)
            && matches!(shape.capture_pattern, CapturePattern::Whole)
        {
            let boxed: Box<[Box<[u8]>]> = self.union.iter().map(|&bytes| bytes.into()).collect();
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
                            expected: classify::fact_set(WordList(boxed)),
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
    fn push_group(&mut self, group: &'b CompiledOrGroup) {
        if group.0.len() < 2 || group.0.len() > 16 {
            return;
        }
        let Some(first_branch) = group.0.first() else {
            return;
        };
        self.collect_candidates(first_branch);
        if self.candidates.is_empty() {
            return;
        }
        for (offset, branch) in group.0.iter().skip(1).enumerate() {
            self.index_branch(offset + 1, branch);
        }
        let branch_count = group.0.len();
        for idx in 0..self.candidates.len() {
            if let Some(&(slot, prop)) = self.candidates.get(idx) {
                self.push_candidate_union(branch_count, slot, prop);
            }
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
    let mut pusher = OrUnionPusher::new(root, col_slots);
    for group in or_groups {
        pusher.push_group(group);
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
    } = FactConstExtractor::extract(cond)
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
            let SlotTarget::Slot(slot) = FactConstExtractor::eligible_slot(cond) else {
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
            match FactConstExtractor::extract(cond) {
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
        expected: CompiledFactConst::Regex(compiled.into()),
    }
}

/// Stateless extractor lowering single-slot constant/regex fact predicates.
struct FactConstExtractor;

impl FactConstExtractor {
    /// Returns the constrained slot if `cond` can be lowered as a single-slot constant/regex fact test.
    fn eligible_slot(cond: &CompiledCondition) -> SlotTarget {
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
                && is_ascii_no_upper(bytes.as_ref().as_bytes()) == Flag::Raised =>
            {
                SlotTarget::Slot(*slot)
            }
            (
                MatchValue::Lower(inner),
                Comparison::In | Comparison::NotIn,
                MatchValue::ByteSet(byte_set),
            ) if let MatchValue::Read(slot, MatchProperty::Fact(prop)) = inner.as_ref()
                && is_pushable_fact(*prop) == Flag::Raised
                && byte_set_is_ascii_no_upper(byte_set.as_slice()) == Flag::Raised =>
            {
                SlotTarget::Slot(*slot)
            }
            _ => SlotTarget::Absent,
        }
    }

    /// Extracts a pushable constant or regex comparison against a single slot's syntax fact.
    fn extract(cond: &CompiledCondition) -> FactConstMatch {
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
                expected: classify::fact_set(WordList(
                    byte_set
                        .iter()
                        .map(|bytes| bytes.as_ref().as_bytes().into())
                        .collect(),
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
}
