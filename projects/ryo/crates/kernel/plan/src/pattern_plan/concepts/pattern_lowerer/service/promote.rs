//! `Exists`-only single-slot predicate promotion and dead `CaptureMode::Operand` demotion.

use super::super::constants::EMPTY_WORD;
use super::super::types::{
    DirectSlot, FactPromoteClass, HasCaptureRegex, IndexWork, OrderCmpKind, PathSeal,
    PendingSlotTest, PromoteOutcome, PromotedSlotTest, ReadySlotBatch, RefWork, ScalarFactRegex,
    SlotBindMeta, SlotWalkItem,
};
use super::invert_selectivity;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchProperty, MatchValue, PolicyRequest, PolicyScope, Seal, Series,
    SpanBound, StructuralFactValue, StructuralMatch, StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::{SyntaxProperty, WordText};
use ryo_relations::table::types::Count;
use std::collections::BTreeMap;
use std::mem;
use std::ops::ControlFlow;

/// Classify a `SyntaxProperty` for single-slot predicate promotion.
const fn classify_fact_property(property: SyntaxProperty) -> FactPromoteClass {
    match property {
        SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::BindingDeclaration => FactPromoteClass::Collection,
        SyntaxProperty::FlowPath | SyntaxProperty::ExpressionKey => FactPromoteClass::Deferred,
        SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::NumericExact
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternStatus => FactPromoteClass::Scalar,
    }
}

/// Classify whether a scalar `SyntaxProperty` supports inline regex (`Matches` / `Excludes`).
const fn scalar_fact_regex_ok(property: SyntaxProperty) -> ScalarFactRegex {
    match property {
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix => ScalarFactRegex::Allowed,
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey => ScalarFactRegex::Refused,
    }
}

/// Flip an ordering comparison when swapping left and right operands.
const fn flip_comparison(comparison: Comparison) -> Comparison {
    match comparison {
        Comparison::Less => Comparison::Greater,
        Comparison::AtMost => Comparison::AtLeast,
        Comparison::Greater => Comparison::Less,
        Comparison::AtLeast => Comparison::AtMost,
        other @ (Comparison::Equal
        | Comparison::Unequal
        | Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob) => other,
    }
}

/// Classify whether `comparison` is an ordering or equality comparison.
const fn classify_order_cmp(comparison: Comparison) -> OrderCmpKind {
    if matches!(
        comparison,
        Comparison::Equal
            | Comparison::Unequal
            | Comparison::Less
            | Comparison::AtMost
            | Comparison::Greater
            | Comparison::AtLeast
    ) {
        OrderCmpKind::Order
    } else {
        OrderCmpKind::Other
    }
}

/// Extract any capture slot bound directly on `shape`.
const fn direct_slot(shape: &StructuralMatch) -> DirectSlot {
    match shape.capture {
        CaptureMode::Project => DirectSlot::Slot(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => DirectSlot::Slot(slot),
        CaptureMode::Local => DirectSlot::None,
    }
}

/// Collect all capture slots that read a multi-row collection property anywhere in `clause`.
fn collect_collection_slots(clause: &MatchClause) -> FxHashSet<Count> {
    let mut col_slots = FxHashSet::with_hasher(FxBuildHasher);
    let mut stack: Vec<SlotWalkItem<'_>> = clause
        .conditions
        .iter()
        .chain(
            clause
                .or_groups
                .iter()
                .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
        )
        .flat_map(|cond| {
            [
                SlotWalkItem::Value(&cond.left),
                SlotWalkItem::Value(&cond.right),
            ]
        })
        .collect();
    while let Some(item) = stack.pop() {
        match item {
            SlotWalkItem::Value(cur) => match cur {
                MatchValue::Read(slot, MatchProperty::Fact(prop))
                    if classify_fact_property(*prop) == FactPromoteClass::Collection =>
                {
                    col_slots.extend([*slot]);
                }
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                    stack.push(SlotWalkItem::Series(series));
                }
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner)
                | MatchValue::CountMatches(inner, _)
                | MatchValue::DistinctMatches(inner, _)
                | MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner)
                | MatchValue::PriorCountInFile(inner)
                | MatchValue::CountInFile(inner) => stack.push(SlotWalkItem::Value(inner)),
                MatchValue::Tuple(items) => stack.extend(items.iter().map(SlotWalkItem::Value)),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    stack.push(SlotWalkItem::Value(lhs));
                    stack.push(SlotWalkItem::Value(rhs));
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(..)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..) => {}
            },
            SlotWalkItem::Series(cur) => match cur {
                Series::Column(slot, prop)
                    if classify_fact_property(*prop) == FactPromoteClass::Collection =>
                {
                    col_slots.extend([*slot]);
                }
                Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                    stack.push(SlotWalkItem::Series(lhs));
                    stack.push(SlotWalkItem::Series(rhs));
                }
                Series::Value(inner) => stack.push(SlotWalkItem::Value(inner)),
                Series::Start(_) | Series::Column(..) => {}
            },
        }
    }
    col_slots
}

/// Index every slot's binding multiplicity, `Exists`-only status, element class, and capture-regex presence.
fn index_promotable_slots(
    root: &StructuralMatch,
    col_slots: &FxHashSet<Count>,
) -> FxHashMap<Count, MatchElement> {
    let mut meta: BTreeMap<Count, SlotBindMeta> = BTreeMap::new();
    let mut stack = vec![IndexWork::Shape(root, PathSeal::ExistsOnly)];
    while let Some(item) = stack.pop() {
        match item {
            IndexWork::Shape(shape, path_seal) => {
                if let DirectSlot::Slot(slot) = direct_slot(shape) {
                    if let Some(existing) = meta.get_mut(&slot) {
                        existing.occurrences.0 = existing.occurrences.0.saturating_add(1_usize);
                        if path_seal == PathSeal::Bounded {
                            existing.path_seal = PathSeal::Bounded;
                        }
                    } else {
                        meta.extend([(
                            slot,
                            SlotBindMeta {
                                occurrences: Count(1),
                                path_seal,
                                element: shape.element,
                                has_capture_regex: HasCaptureRegex::No,
                            },
                        )]);
                    }
                    stack.extend(shape.tests.iter().map(|test| IndexWork::Test(slot, test)));
                }
                stack.extend(shape.edges.iter().rev().map(|edge| {
                    let child_seal = match (path_seal, edge.seal) {
                        (PathSeal::ExistsOnly, Seal::Exists) => PathSeal::ExistsOnly,
                        _ => PathSeal::Bounded,
                    };
                    IndexWork::Shape(&edge.target, child_seal)
                }));
            }
            IndexWork::Test(slot, test) => {
                if matches!(test, StructuralTest::Capture(_))
                    && let Some(existing) = meta.get_mut(&slot)
                {
                    existing.has_capture_regex = HasCaptureRegex::Yes;
                }
            }
        }
    }
    let mut promotable = FxHashMap::with_hasher(FxBuildHasher);
    for (slot, entry) in meta {
        if entry.occurrences.0 == 1_usize
            && entry.path_seal == PathSeal::ExistsOnly
            && entry.has_capture_regex == HasCaptureRegex::No
            && col_slots.get(&slot).is_none()
        {
            promotable.extend([(slot, entry.element)]);
        }
    }
    promotable
}

/// Promote a single-slot scalar `Fact` comparison into `StructuralTest::Fact`.
fn try_promote_fact(
    mut cond: MatchCondition,
    promotable: &FxHashMap<Count, MatchElement>,
) -> PromoteOutcome {
    let cmp = cond.comparison;
    match (&mut cond.left, &mut cond.right) {
        (MatchValue::Read(slot, MatchProperty::Fact(prop)), MatchValue::Bytes(word))
            if promotable.contains_key(slot)
                && classify_fact_property(*prop) == FactPromoteClass::Scalar
                && (classify_order_cmp(cmp) == OrderCmpKind::Order
                    || (matches!(cmp, Comparison::Matches | Comparison::Excludes)
                        && scalar_fact_regex_ok(*prop) == ScalarFactRegex::Allowed)) =>
        {
            PromoteOutcome::Promoted {
                slot: *slot,
                test: StructuralTest::Fact {
                    property: *prop,
                    comparison: cmp,
                    value: StructuralFactValue::Bytes(mem::replace(
                        word,
                        WordText::from(EMPTY_WORD),
                    )),
                },
            }
        }
        (MatchValue::Bytes(word), MatchValue::Read(slot, MatchProperty::Fact(prop)))
            if promotable.contains_key(slot)
                && classify_fact_property(*prop) == FactPromoteClass::Scalar
                && classify_order_cmp(cmp) == OrderCmpKind::Order =>
        {
            PromoteOutcome::Promoted {
                slot: *slot,
                test: StructuralTest::Fact {
                    property: *prop,
                    comparison: flip_comparison(cmp),
                    value: StructuralFactValue::Bytes(mem::replace(
                        word,
                        WordText::from(EMPTY_WORD),
                    )),
                },
            }
        }
        (MatchValue::Read(slot, MatchProperty::Fact(prop)), MatchValue::Number(num))
            if promotable.contains_key(slot)
                && classify_fact_property(*prop) == FactPromoteClass::Scalar
                && classify_order_cmp(cmp) == OrderCmpKind::Order =>
        {
            PromoteOutcome::Promoted {
                slot: *slot,
                test: StructuralTest::Fact {
                    property: *prop,
                    comparison: cmp,
                    value: StructuralFactValue::Number(*num),
                },
            }
        }
        (MatchValue::Number(num), MatchValue::Read(slot, MatchProperty::Fact(prop)))
            if promotable.contains_key(slot)
                && classify_fact_property(*prop) == FactPromoteClass::Scalar
                && classify_order_cmp(cmp) == OrderCmpKind::Order =>
        {
            PromoteOutcome::Promoted {
                slot: *slot,
                test: StructuralTest::Fact {
                    property: *prop,
                    comparison: flip_comparison(cmp),
                    value: StructuralFactValue::Number(*num),
                },
            }
        }
        (MatchValue::Read(slot, MatchProperty::Fact(prop)), MatchValue::ByteSet(words))
            if !words.is_empty()
                && promotable.contains_key(slot)
                && classify_fact_property(*prop) == FactPromoteClass::Scalar
                && matches!(cmp, Comparison::In | Comparison::NotIn) =>
        {
            PromoteOutcome::Promoted {
                slot: *slot,
                test: StructuralTest::Fact {
                    property: *prop,
                    comparison: cmp,
                    value: StructuralFactValue::ByteSet(mem::take(words)),
                },
            }
        }
        _ => PromoteOutcome::Keep(cond),
    }
}

/// Promote a single-slot `Text` comparison into a binding-local `StructuralTest`.
fn try_promote_text(
    mut cond: MatchCondition,
    promotable: &FxHashMap<Count, MatchElement>,
) -> PromoteOutcome {
    let cmp = cond.comparison;
    match (&mut cond.left, &mut cond.right) {
        (MatchValue::Read(slot, MatchProperty::Text), MatchValue::Bytes(word))
            if let Some(&element) = promotable.get(slot) =>
        {
            let slot_val = *slot;
            let is_lexical = matches!(
                element,
                MatchElement::Token | MatchElement::Line | MatchElement::File
            );
            let taken = mem::replace(word, WordText::from(EMPTY_WORD));
            let promoted = match cmp {
                Comparison::Equal => StructuralTest::Source(taken),
                Comparison::Unequal => StructuralTest::ExcludeSource(taken),
                Comparison::StartsWith => StructuralTest::StartsWith(taken),
                Comparison::NotStartsWith => StructuralTest::NotStartsWith(taken),
                Comparison::EndsWith => StructuralTest::EndsWith(taken),
                Comparison::NotEndsWith => StructuralTest::NotEndsWith(taken),
                Comparison::Matches if is_lexical => StructuralTest::Matches(taken),
                Comparison::Excludes if is_lexical => StructuralTest::Excludes(taken),
                Comparison::Less
                | Comparison::AtMost
                | Comparison::Greater
                | Comparison::AtLeast
                | Comparison::Matches
                | Comparison::Excludes
                | Comparison::In
                | Comparison::NotIn
                | Comparison::Glob
                | Comparison::NotGlob => {
                    *word = taken;
                    return PromoteOutcome::Keep(cond);
                }
            };
            PromoteOutcome::Promoted {
                slot: slot_val,
                test: promoted,
            }
        }
        (MatchValue::Bytes(word), MatchValue::Read(slot, MatchProperty::Text))
            if promotable.contains_key(slot)
                && matches!(cmp, Comparison::Equal | Comparison::Unequal) =>
        {
            let taken = mem::replace(word, WordText::from(EMPTY_WORD));
            let test = if cmp == Comparison::Equal {
                StructuralTest::Source(taken)
            } else {
                StructuralTest::ExcludeSource(taken)
            };
            PromoteOutcome::Promoted { slot: *slot, test }
        }
        (MatchValue::Read(slot, MatchProperty::Text), MatchValue::ByteSet(words))
            if !words.is_empty()
                && promotable.contains_key(slot)
                && matches!(cmp, Comparison::In | Comparison::NotIn) =>
        {
            let taken = mem::take(words);
            let test = if cmp == Comparison::In {
                StructuralTest::SourceOneOf(taken)
            } else {
                StructuralTest::ExcludeSourceOneOf(taken)
            };
            PromoteOutcome::Promoted { slot: *slot, test }
        }
        _ => PromoteOutcome::Keep(cond),
    }
}

/// Promote a single-slot `Op` comparison into `StructuralTest::{Op, ExcludeOp, OpSpelling, ExcludeOpSpelling}` with zero allocation.
fn try_promote_op(
    mut cond: MatchCondition,
    promotable: &FxHashMap<Count, MatchElement>,
) -> PromoteOutcome {
    let cmp = cond.comparison;
    match (&mut cond.left, &mut cond.right) {
        (MatchValue::Read(slot, MatchProperty::Op), MatchValue::Bytes(word))
        | (MatchValue::Bytes(word), MatchValue::Read(slot, MatchProperty::Op))
            if promotable
                .get(slot)
                .is_some_and(|el| matches!(el, MatchElement::Node | MatchElement::Element))
                && matches!(cmp, Comparison::Equal | Comparison::Unequal) =>
        {
            let taken = mem::replace(word, WordText::from(EMPTY_WORD));
            let test = if cmp == Comparison::Equal {
                StructuralTest::Op(taken)
            } else {
                StructuralTest::ExcludeOp(taken)
            };
            PromoteOutcome::Promoted { slot: *slot, test }
        }
        (MatchValue::Read(slot, MatchProperty::Op), MatchValue::ByteSet(words))
            if !words.is_empty()
                && promotable
                    .get(slot)
                    .is_some_and(|el| matches!(el, MatchElement::Node | MatchElement::Element))
                && matches!(cmp, Comparison::In | Comparison::NotIn) =>
        {
            let taken = mem::take(words);
            let test = if cmp == Comparison::In {
                StructuralTest::OpSpelling(taken)
            } else {
                StructuralTest::ExcludeOpSpelling(taken)
            };
            PromoteOutcome::Promoted { slot: *slot, test }
        }
        _ => PromoteOutcome::Keep(cond),
    }
}

/// Collect capture slot references from `clause.conditions` and `clause.or_groups`.
fn collect_condition_slot_refs(clause: &MatchClause) -> FxHashSet<Count> {
    let mut referenced = FxHashSet::with_hasher(FxBuildHasher);
    let mut val_stack: Vec<SlotWalkItem<'_>> = clause
        .conditions
        .iter()
        .chain(
            clause
                .or_groups
                .iter()
                .flat_map(|group| group.0.iter().flat_map(|branch| branch.iter())),
        )
        .flat_map(|cond| {
            [
                SlotWalkItem::Value(&cond.left),
                SlotWalkItem::Value(&cond.right),
            ]
        })
        .collect();
    while let Some(item) = val_stack.pop() {
        match item {
            SlotWalkItem::Value(cur) => match cur {
                MatchValue::Read(slot, _)
                | MatchValue::LeadingGap(slot)
                | MatchValue::TrailingGap(slot)
                | MatchValue::AncestorCount(slot, _)
                | MatchValue::ChildCount(slot, _) => referenced.extend([*slot]),
                MatchValue::Between(lhs, rhs) => referenced.extend([*lhs, *rhs]),
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                    val_stack.push(SlotWalkItem::Series(series));
                }
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner)
                | MatchValue::CountMatches(inner, _)
                | MatchValue::DistinctMatches(inner, _)
                | MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner)
                | MatchValue::PriorCountInFile(inner)
                | MatchValue::CountInFile(inner) => val_stack.push(SlotWalkItem::Value(inner)),
                MatchValue::Tuple(items) => {
                    val_stack.extend(items.iter().map(SlotWalkItem::Value));
                }
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    val_stack.push(SlotWalkItem::Value(lhs));
                    val_stack.push(SlotWalkItem::Value(rhs));
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_) => {}
            },
            SlotWalkItem::Series(cur) => match cur {
                Series::Start(slot) | Series::Column(slot, _) => referenced.extend([*slot]),
                Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                    val_stack.push(SlotWalkItem::Series(lhs));
                    val_stack.push(SlotWalkItem::Series(rhs));
                }
                Series::Value(inner) => val_stack.push(SlotWalkItem::Value(inner)),
            },
        }
    }
    referenced
}

/// Collect every capture slot still referenced externally across `extent`, `suppression`,
/// `pinned_slots`, `conditions`, `or_groups`, `EdgeKey`, and inline `StructuralTest::Join`.
fn collect_external_slot_refs(clause: &MatchClause, pinned_slots: &[Count]) -> FxHashSet<Count> {
    let mut referenced = collect_condition_slot_refs(clause);
    referenced.extend([Count(0)]);
    referenced.extend(pinned_slots.iter().copied());
    let bound_slot = |bound: SpanBound| match bound {
        SpanBound::Start(slot)
        | SpanBound::End(slot)
        | SpanBound::LineStart(slot)
        | SpanBound::NextLine(slot) => slot,
    };
    match clause.extent {
        MatchExtent::Span(slot)
        | MatchExtent::Exclude(slot)
        | MatchExtent::ExcludeSpan(slot)
        | MatchExtent::Keyed(slot) => referenced.extend([slot]),
        MatchExtent::Bounds(lhs, rhs) | MatchExtent::ExcludeBounds(lhs, rhs) => {
            referenced.extend([bound_slot(lhs), bound_slot(rhs)]);
        }
        MatchExtent::First | MatchExtent::Single | MatchExtent::Line | MatchExtent::ExcludeLine => {
        }
    }
    if let EmissionPolicy::Suppress(PolicyRequest {
        owner: PolicyScope::Binding(slot),
        ..
    }) = &clause.suppression
    {
        referenced.extend([*slot]);
    }
    let mut ref_stack = vec![RefWork::Shape(&clause.root)];
    while let Some(item) = ref_stack.pop() {
        match item {
            RefWork::Shape(cur) => {
                ref_stack.extend(cur.tests.iter().map(RefWork::Test));
                ref_stack.extend(cur.edges.iter().map(RefWork::Edge));
            }
            RefWork::Test(test) => {
                if let ControlFlow::Break(slot) = invert_selectivity::join_test_slot(test) {
                    referenced.extend([slot]);
                }
            }
            RefWork::Edge(edge) => {
                if let EdgeKey::Equal { sibling, owner, .. } = edge.key {
                    referenced.extend([sibling, owner]);
                }
                if let EdgePath::ThroughAny(branches) = &edge.through {
                    ref_stack.extend(
                        branches
                            .iter()
                            .flat_map(|branch| branch.tests.iter().map(RefWork::Test)),
                    );
                }
                ref_stack.push(RefWork::Shape(&edge.target));
            }
        }
    }
    referenced
}

impl ReadySlotBatch {
    /// Move all promoted tests targeting `slot` onto `shape.tests`, returning the count attached.
    fn attach_for_slot(&mut self, shape: &mut StructuralMatch, slot: Count) -> Count {
        let start = self.items.partition_point(|entry| entry.slot < slot);
        let Some(tail) = self.items.get_mut(start..) else {
            return Count(0_usize);
        };
        let mut attached = 0_usize;
        for entry in tail {
            if entry.slot != slot {
                break;
            }
            let PendingSlotTest::Pending(ready) =
                mem::replace(&mut entry.test, PendingSlotTest::Attached)
            else {
                continue;
            };
            shape.tests.push(ready);
            attached += 1_usize;
        }
        Count(attached)
    }
}

/// Promote eligible `Exists`-only single-slot predicates onto their target shapes and demote
/// any non-root `CaptureMode::Operand(s)` with zero remaining external references to `CaptureMode::Local`.
pub(super) fn promote_exists_predicates_and_demote_dead_operands(
    clause: &mut MatchClause,
    pinned_slots: &[Count],
) {
    let mut ready = ReadySlotBatch { items: Vec::new() };
    if !clause.conditions.is_empty() {
        let col_slots = collect_collection_slots(clause);
        let promotable = index_promotable_slots(&clause.root, &col_slots);
        if !promotable.is_empty() {
            let old_conditions = mem::take(&mut clause.conditions);
            ready.items.reserve(old_conditions.len());
            let mut kept = Vec::with_capacity(old_conditions.len());
            for cond in old_conditions {
                let outcome = match try_promote_fact(cond, &promotable) {
                    found @ PromoteOutcome::Promoted { .. } => found,
                    PromoteOutcome::Keep(unmatched) => {
                        match try_promote_text(unmatched, &promotable) {
                            found @ PromoteOutcome::Promoted { .. } => found,
                            PromoteOutcome::Keep(remaining_cond) => {
                                try_promote_op(remaining_cond, &promotable)
                            }
                        }
                    }
                };
                match outcome {
                    PromoteOutcome::Keep(kept_cond) => kept.push(kept_cond),
                    PromoteOutcome::Promoted { slot, test } => {
                        let order = Count(ready.items.len());
                        ready.items.push(PromotedSlotTest {
                            slot,
                            order,
                            test: PendingSlotTest::Pending(test),
                        });
                    }
                }
            }
            clause.conditions = kept;
        }
    }
    if !ready.items.is_empty() {
        ready
            .items
            .sort_unstable_by_key(|entry| (entry.slot, entry.order));
        let mut remaining = ready.items.len();
        let mut attach_stack = vec![&mut clause.root];
        while let Some(shape) = attach_stack.pop() {
            if let DirectSlot::Slot(slot) = direct_slot(shape) {
                remaining = remaining.saturating_sub(ready.attach_for_slot(shape, slot).0);
                if remaining == 0_usize {
                    break;
                }
            }
            attach_stack.extend(
                shape
                    .edges
                    .iter_mut()
                    .rev()
                    .filter(|edge| edge.seal == Seal::Exists)
                    .map(|edge| &mut edge.target),
            );
        }
    }
    if !clause.root.edges.is_empty() || matches!(clause.root.capture, CaptureMode::Operand(_)) {
        let referenced = collect_external_slot_refs(clause, pinned_slots);
        let mut demote_stack = vec![&mut clause.root];
        while let Some(shape) = demote_stack.pop() {
            if let CaptureMode::Operand(slot) = shape.capture
                && referenced.get(&slot).is_none()
            {
                shape.capture = CaptureMode::Local;
            }
            demote_stack.extend(shape.edges.iter_mut().rev().map(|edge| &mut edge.target));
        }
    }
}
