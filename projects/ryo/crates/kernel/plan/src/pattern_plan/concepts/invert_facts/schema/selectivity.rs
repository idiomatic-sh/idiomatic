//! Positive literal/name/op/tag selectivity analysis for `Up-Then-Fan-Out` root inversion.

use super::InvertPresence;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchProperty, MatchValue, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::SyntaxProperty;
use ryo_table::table::types::Count;
use std::ops::ControlFlow;

/// Upper bound on exact set size (`in [...]`, `Tag`, `OpSpelling`) still treated as selective.
const MAX_SELECTIVE_SET_LEN: usize = 64;

/// Tightest positive selective filter depth reachable from a node through direct positive `Field` hops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum NarrowFieldDepth {
    /// No positive selective filter on self or within two direct positive `Field` hops.
    None,
    /// Positive selective filter directly on this node (depth 0).
    SelfNode,
    /// Positive selective filter on a direct positive `Field` child (depth 1).
    Field1,
    /// Positive selective filter on a depth-2 direct positive `Field` chain (depth 2).
    Field2,
}

/// Depth obtained by advancing one direct positive `Field` hop upward from a child.
pub(in crate::pattern_plan) struct SteppedFieldDepth(pub(in crate::pattern_plan) NarrowFieldDepth);

impl From<NarrowFieldDepth> for SteppedFieldDepth {
    fn from(child: NarrowFieldDepth) -> Self {
        Self(match child {
            NarrowFieldDepth::SelfNode => NarrowFieldDepth::Field1,
            NarrowFieldDepth::Field1 => NarrowFieldDepth::Field2,
            NarrowFieldDepth::Field2 | NarrowFieldDepth::None => NarrowFieldDepth::None,
        })
    }
}

/// Tighter (shallower) of two `NarrowFieldDepth` classifications.
pub(in crate::pattern_plan) struct TighterFieldDepth(pub(in crate::pattern_plan) NarrowFieldDepth);

impl From<(NarrowFieldDepth, NarrowFieldDepth)> for TighterFieldDepth {
    fn from((lhs, rhs): (NarrowFieldDepth, NarrowFieldDepth)) -> Self {
        Self(match (lhs, rhs) {
            (NarrowFieldDepth::SelfNode, _) | (_, NarrowFieldDepth::SelfNode) => {
                NarrowFieldDepth::SelfNode
            }
            (NarrowFieldDepth::Field1, _) | (_, NarrowFieldDepth::Field1) => {
                NarrowFieldDepth::Field1
            }
            (NarrowFieldDepth::Field2, _) | (_, NarrowFieldDepth::Field2) => {
                NarrowFieldDepth::Field2
            }
            (NarrowFieldDepth::None, NarrowFieldDepth::None) => NarrowFieldDepth::None,
        })
    }
}

/// Whether a `SyntaxProperty` carries a high-cardinality literal, name, or constant discriminator.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SelectiveSyntaxProp {
    /// High-cardinality literal, name, spelling, or target property.
    Yes,
    /// Low-cardinality flag, structural identity, or non-lexical property.
    No,
}

impl From<SyntaxProperty> for SelectiveSyntaxProp {
    fn from(property: SyntaxProperty) -> Self {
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
            | SyntaxProperty::ConstantKey => Self::Yes,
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
            | SyntaxProperty::PatternReference => Self::No,
        }
    }
}

/// Classification of one local `StructuralTest` as a positive selective discriminator.
pub(in crate::pattern_plan) struct SelectiveTestCheck(pub(in crate::pattern_plan) InvertPresence);

impl From<&StructuralTest> for SelectiveTestCheck {
    fn from(test: &StructuralTest) -> Self {
        let selective = match test {
            StructuralTest::Source(_)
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
                SelectiveSyntaxProp::from(*property) == SelectiveSyntaxProp::Yes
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
            | StructuralTest::ExcludeOpSpelling(_)
            | StructuralTest::ExcludeSourceOneOf(_)
            | StructuralTest::NotStartsWith(_)
            | StructuralTest::NotEndsWith(_)
            | StructuralTest::LineHead
            | StructuralTest::Join { .. } => false,
        };
        Self(if selective {
            InvertPresence::Yes
        } else {
            InvertPresence::No
        })
    }
}

/// Single-slot property read extracted from a `MatchValue` (unwrapping `Lower` iteratively).
enum UnwrappedSlotRead {
    /// No single-slot selective property read.
    None,
    /// Single-slot read of a selective text/op/fact property.
    Selective(Count),
    /// Single-slot read of an exact line number (`MatchProperty::Line`).
    ExactLine(Count),
}

impl From<&MatchValue> for UnwrappedSlotRead {
    fn from(value: &MatchValue) -> Self {
        let mut cur = value;
        while let MatchValue::Lower(inner) = cur {
            cur = inner;
        }
        let MatchValue::Read(slot, prop) = cur else {
            return Self::None;
        };
        match prop {
            MatchProperty::Text | MatchProperty::Op => Self::Selective(*slot),
            MatchProperty::Fact(fact)
                if SelectiveSyntaxProp::from(*fact) == SelectiveSyntaxProp::Yes =>
            {
                Self::Selective(*slot)
            }
            MatchProperty::Line => Self::ExactLine(*slot),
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
            | MatchProperty::Column => Self::None,
        }
    }
}

/// Extracted capture slot constrained by one positive selective clause-level `MatchCondition`.
enum ConditionSelectiveSlot {
    /// Condition does not establish a positive selective filter on a single slot.
    None,
    /// Condition constrains this capture slot selectively.
    Slot(Count),
}

impl From<&MatchCondition> for ConditionSelectiveSlot {
    fn from(cond: &MatchCondition) -> Self {
        match UnwrappedSlotRead::from(&cond.left) {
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
                    return Self::Slot(slot);
                }
            }
            UnwrappedSlotRead::ExactLine(slot) => {
                if cond.comparison == Comparison::Equal
                    && matches!(cond.right, MatchValue::Number(_))
                {
                    return Self::Slot(slot);
                }
            }
            UnwrappedSlotRead::None => {}
        }
        if cond.comparison == Comparison::Equal {
            match (UnwrappedSlotRead::from(&cond.right), &cond.left) {
                (
                    UnwrappedSlotRead::Selective(slot),
                    MatchValue::Bytes(_) | MatchValue::Number(_),
                )
                | (UnwrappedSlotRead::ExactLine(slot), MatchValue::Number(_)) => {
                    return Self::Slot(slot);
                }
                _ => {}
            }
        }
        Self::None
    }
}

/// Pre-indexed set of capture slots constrained by positive selective clause-level `MatchCondition`s.
pub(in crate::pattern_plan) struct SelectiveConditionSlots {
    /// Capture slots with at least one positive selective literal/name/op/set/regex condition.
    pub(in crate::pattern_plan) slots: FxHashSet<Count>,
}

impl From<&[MatchCondition]> for SelectiveConditionSlots {
    fn from(conditions: &[MatchCondition]) -> Self {
        let mut slots = FxHashSet::with_hasher(FxBuildHasher);
        for cond in conditions {
            if let ConditionSelectiveSlot::Slot(slot) = ConditionSelectiveSlot::from(cond) {
                slots.extend([slot]);
            }
        }
        Self { slots }
    }
}

/// Direct capture slot extracted from one `StructuralMatch`.
pub(in crate::pattern_plan) struct DirectCaptureSlot(
    pub(in crate::pattern_plan) ControlFlow<Count>,
);

impl From<&StructuralMatch> for DirectCaptureSlot {
    fn from(shape: &StructuralMatch) -> Self {
        Self(match shape.capture {
            CaptureMode::Project => ControlFlow::Break(Count(0)),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => ControlFlow::Break(slot),
            CaptureMode::Local => ControlFlow::Continue(()),
        })
    }
}

/// Inline join slot extracted from one `StructuralTest`.
pub(in crate::pattern_plan) struct JoinTestSlot(pub(in crate::pattern_plan) ControlFlow<Count>);

impl From<&StructuralTest> for JoinTestSlot {
    fn from(test: &StructuralTest) -> Self {
        Self(match test {
            StructuralTest::Join { other_slot, .. } => ControlFlow::Break(*other_slot),
            StructuralTest::Matches(_)
            | StructuralTest::Excludes(_)
            | StructuralTest::Capture(_)
            | StructuralTest::Tag(_)
            | StructuralTest::OpSpelling(_)
            | StructuralTest::ExcludeOpSpelling(_)
            | StructuralTest::Source(_)
            | StructuralTest::SourceOneOf(_)
            | StructuralTest::ExcludeSourceOneOf(_)
            | StructuralTest::StartsWith(_)
            | StructuralTest::NotStartsWith(_)
            | StructuralTest::EndsWith(_)
            | StructuralTest::NotEndsWith(_)
            | StructuralTest::Line(_)
            | StructuralTest::LineHead
            | StructuralTest::Fact { .. } => ControlFlow::Continue(()),
        })
    }
}
