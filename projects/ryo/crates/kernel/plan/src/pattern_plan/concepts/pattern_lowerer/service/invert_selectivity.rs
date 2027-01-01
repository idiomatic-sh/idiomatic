//! Positive literal/name/op/tag selectivity analysis for `Up-Then-Fan-Out` root inversion.

use super::super::constants::MAX_SELECTIVE_SET_LEN;
use crate::pattern_plan::concepts::lowerer_invert::types::{
    ConditionSelectiveSlot, InvertPresence, NarrowFieldDepth, SelectiveConditionSlots,
    SelectiveSyntaxProp, UnwrappedSlotRead,
};
use crate::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchProperty, MatchValue, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::table::types::Count;
use std::ops::ControlFlow;

/// Advance a direct positive `Field` selectivity depth by one hop upward.
pub(super) fn step_field_depth(child: NarrowFieldDepth) -> NarrowFieldDepth {
    match child {
        NarrowFieldDepth::SelfNode => NarrowFieldDepth::Field1,
        NarrowFieldDepth::Field1 => NarrowFieldDepth::Field2,
        NarrowFieldDepth::Field2 | NarrowFieldDepth::None => NarrowFieldDepth::None,
    }
}

/// Choose the tighter (shallower) of two `NarrowFieldDepth` classifications.
pub(super) fn tighter_field_depth(
    lhs: NarrowFieldDepth,
    rhs: NarrowFieldDepth,
) -> NarrowFieldDepth {
    match (lhs, rhs) {
        (NarrowFieldDepth::SelfNode, _) | (_, NarrowFieldDepth::SelfNode) => {
            NarrowFieldDepth::SelfNode
        }
        (NarrowFieldDepth::Field1, _) | (_, NarrowFieldDepth::Field1) => NarrowFieldDepth::Field1,
        (NarrowFieldDepth::Field2, _) | (_, NarrowFieldDepth::Field2) => NarrowFieldDepth::Field2,
        (NarrowFieldDepth::None, NarrowFieldDepth::None) => NarrowFieldDepth::None,
    }
}

/// Classify whether a `SyntaxProperty` carries a high-cardinality literal, name, or constant discriminator.
fn is_selective_syntax_prop(property: SyntaxProperty) -> SelectiveSyntaxProp {
    match property {
        SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::ConstantKey => SelectiveSyntaxProp::Yes,
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StringEscaped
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
        | SyntaxProperty::PatternReference => SelectiveSyntaxProp::No,
    }
}

/// Classify one local `StructuralTest` as a positive selective discriminator.
pub(super) fn is_selective_test(test: &StructuralTest) -> InvertPresence {
    let selective = match test {
        StructuralTest::Source(_)
        | StructuralTest::Op(_)
        | StructuralTest::Matches(_)
        | StructuralTest::Capture(_)
        | StructuralTest::Line(_) => true,
        StructuralTest::SourceOneOf(words) | StructuralTest::OpSpelling(words) => {
            !words.is_empty() && words.len() <= MAX_SELECTIVE_SET_LEN
        }
        StructuralTest::Tag(kinds) => !kinds.is_empty() && kinds.len() <= MAX_SELECTIVE_SET_LEN,
        StructuralTest::StartsWith(word) | StructuralTest::EndsWith(word) => {
            !word.as_ref().is_empty()
        }
        StructuralTest::Fact {
            property,
            comparison,
            value,
        } => {
            is_selective_syntax_prop(*property) == SelectiveSyntaxProp::Yes
                && match (comparison, value) {
                    (
                        Comparison::Equal,
                        StructuralFactValue::Bytes(_) | StructuralFactValue::Number(_),
                    )
                    | (Comparison::Matches | Comparison::Glob, StructuralFactValue::Bytes(_)) => {
                        true
                    }
                    (
                        Comparison::StartsWith | Comparison::EndsWith,
                        StructuralFactValue::Bytes(word),
                    ) => !word.as_ref().is_empty(),
                    (Comparison::In, StructuralFactValue::ByteSet(words)) => {
                        !words.is_empty() && words.len() <= MAX_SELECTIVE_SET_LEN
                    }
                    _ => false,
                }
        }
        StructuralTest::Excludes(_)
        | StructuralTest::ExcludeOp(_)
        | StructuralTest::ExcludeOpSpelling(_)
        | StructuralTest::ExcludeSource(_)
        | StructuralTest::ExcludeSourceOneOf(_)
        | StructuralTest::NotStartsWith(_)
        | StructuralTest::NotEndsWith(_)
        | StructuralTest::LineHead
        | StructuralTest::Join { .. } => false,
    };
    if selective {
        InvertPresence::Yes
    } else {
        InvertPresence::No
    }
}

/// Extract a single-slot selective property read from `value` (unwrapping `Lower` iteratively).
pub(super) fn unwrap_slot_read(value: &MatchValue) -> UnwrappedSlotRead {
    let mut cur = value;
    while let MatchValue::Lower(inner) = cur {
        cur = inner;
    }
    let MatchValue::Read(slot, prop) = cur else {
        return UnwrappedSlotRead::None;
    };
    match prop {
        MatchProperty::Text | MatchProperty::Op => UnwrappedSlotRead::Selective(*slot),
        MatchProperty::Fact(fact)
            if is_selective_syntax_prop(*fact) == SelectiveSyntaxProp::Yes =>
        {
            UnwrappedSlotRead::Selective(*slot)
        }
        MatchProperty::Line => UnwrappedSlotRead::ExactLine(*slot),
        MatchProperty::Fact(_)
        | MatchProperty::File
        | MatchProperty::FileLines
        | MatchProperty::FileExecutable
        | MatchProperty::FileModule
        | MatchProperty::FileReadable
        | MatchProperty::FieldIndex
        | MatchProperty::Start
        | MatchProperty::End
        | MatchProperty::EndLine
        | MatchProperty::Column => UnwrappedSlotRead::None,
    }
}

/// Extract the capture slot constrained by one positive selective clause-level `MatchCondition`.
fn condition_selective_slot(cond: &MatchCondition) -> ConditionSelectiveSlot {
    match unwrap_slot_read(&cond.left) {
        UnwrappedSlotRead::Selective(slot) => {
            let selective = match (cond.comparison, &cond.right) {
                (Comparison::Equal, MatchValue::Bytes(_) | MatchValue::Number(_))
                | (Comparison::Matches | Comparison::Glob, MatchValue::Bytes(_)) => true,
                (Comparison::StartsWith | Comparison::EndsWith, MatchValue::Bytes(word)) => {
                    !word.as_ref().is_empty()
                }
                (Comparison::In, MatchValue::ByteSet(words)) => {
                    !words.is_empty() && words.len() <= MAX_SELECTIVE_SET_LEN
                }
                _ => false,
            };
            if selective {
                return ConditionSelectiveSlot::Slot(slot);
            }
        }
        UnwrappedSlotRead::ExactLine(slot) => {
            if cond.comparison == Comparison::Equal && matches!(cond.right, MatchValue::Number(_)) {
                return ConditionSelectiveSlot::Slot(slot);
            }
        }
        UnwrappedSlotRead::None => {}
    }
    if cond.comparison == Comparison::Equal {
        match (unwrap_slot_read(&cond.right), &cond.left) {
            (UnwrappedSlotRead::Selective(slot), MatchValue::Bytes(_) | MatchValue::Number(_))
            | (UnwrappedSlotRead::ExactLine(slot), MatchValue::Number(_)) => {
                return ConditionSelectiveSlot::Slot(slot);
            }
            _ => {}
        }
    }
    ConditionSelectiveSlot::None
}

/// Pre-index all capture slots constrained by positive selective clause-level `MatchCondition`s.
pub(super) fn index_selective_condition_slots(
    conditions: &[MatchCondition],
) -> SelectiveConditionSlots {
    let mut slots = FxHashSet::with_hasher(FxBuildHasher);
    for cond in conditions {
        if let ConditionSelectiveSlot::Slot(slot) = condition_selective_slot(cond) {
            slots.extend([slot]);
        }
    }
    SelectiveConditionSlots { slots }
}

/// Check whether a shape's direct capture slot is selectively constrained by `selective_slots`.
pub(super) fn shape_condition_selectivity(
    shape: &StructuralMatch,
    selective_slots: &SelectiveConditionSlots,
) -> InvertPresence {
    match direct_capture_slot(shape) {
        ControlFlow::Break(slot) if selective_slots.slots.contains(&slot) => InvertPresence::Yes,
        ControlFlow::Break(_) | ControlFlow::Continue(()) => InvertPresence::No,
    }
}

/// Extract the direct capture slot from one `StructuralMatch`.
pub(super) fn direct_capture_slot(shape: &StructuralMatch) -> ControlFlow<Count> {
    match shape.capture {
        CaptureMode::Project => ControlFlow::Break(Count(0)),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => ControlFlow::Break(slot),
        CaptureMode::Local => ControlFlow::Continue(()),
    }
}

/// Extract the referenced outer slot from an inline `StructuralTest::Join`.
pub(super) fn join_test_slot(test: &StructuralTest) -> ControlFlow<Count> {
    match test {
        StructuralTest::Join { other_slot, .. } => ControlFlow::Break(*other_slot),
        StructuralTest::Matches(_)
        | StructuralTest::Excludes(_)
        | StructuralTest::Capture(_)
        | StructuralTest::Tag(_)
        | StructuralTest::Op(_)
        | StructuralTest::ExcludeOp(_)
        | StructuralTest::OpSpelling(_)
        | StructuralTest::ExcludeOpSpelling(_)
        | StructuralTest::Source(_)
        | StructuralTest::ExcludeSource(_)
        | StructuralTest::SourceOneOf(_)
        | StructuralTest::ExcludeSourceOneOf(_)
        | StructuralTest::StartsWith(_)
        | StructuralTest::NotStartsWith(_)
        | StructuralTest::EndsWith(_)
        | StructuralTest::NotEndsWith(_)
        | StructuralTest::Line(_)
        | StructuralTest::LineHead
        | StructuralTest::Fact { .. } => ControlFlow::Continue(()),
    }
}
