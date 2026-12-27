//! Compile-time validation helpers for bounded regex guards and scalar `or` groups.

use super::FactRegexEligibility;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchElement, MatchProperty, MatchValue, OrBranches,
    PatternFault, Series, StructuralMatch,
};
use ryo_relations::description::types::SyntaxProperty;
use ryo_table::table::types::Count;
use std::ops::ControlFlow;

/// Element class of a captured slot inside a lowered `StructuralMatch`.
struct BindingElement(ControlFlow<MatchElement>);

impl From<(&StructuralMatch, Count)> for BindingElement {
    fn from((shape, slot): (&StructuralMatch, Count)) -> Self {
        let mode = if slot == Count(0) {
            CaptureMode::Project
        } else {
            CaptureMode::Operand(slot)
        };
        if shape.capture == mode {
            return Self(ControlFlow::Break(shape.element));
        }
        let mut stack: Vec<&StructuralMatch> =
            shape.edges.iter().rev().map(|edge| &edge.target).collect();
        while let Some(current) = stack.pop() {
            if current.capture == mode {
                return Self(ControlFlow::Break(current.element));
            }
            stack.extend(current.edges.iter().rev().map(|edge| &edge.target));
        }
        Self(ControlFlow::Continue(()))
    }
}

/// Classification of whether a value is a bounded regex target.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RegexTarget {
    /// Bounded fact or lexical token/line text.
    Allowed,
    /// Unbounded composite syntax subtree text.
    Refused,
}

/// Verify that every regex comparison or regex count in `guard` targets a lexical element or bounded fact.
pub(super) fn check_regex_guard(
    root: &StructuralMatch,
    guard: &MatchCondition,
) -> Result<(), PatternFault> {
    let classify_regex_target = |mut value: &MatchValue| -> RegexTarget {
        while let MatchValue::Lower(inner)
        | MatchValue::NaturalKey(inner)
        | MatchValue::FirstInFile(inner)
        | MatchValue::PrevInFile(inner) = value
        {
            value = inner;
        }
        let allowed_fact = matches!(
            value,
            MatchValue::Between(_, _)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::Read(_, MatchProperty::File | MatchProperty::FileModule)
        ) || matches!(
            value,
            MatchValue::Read(_, MatchProperty::Fact(prop))
                if FactRegexEligibility::from(*prop) == FactRegexEligibility::Allowed
        );
        let allowed_lexical = matches!(
            value,
            MatchValue::Read(slot, MatchProperty::Text)
                if matches!(
                    BindingElement::from((root, *slot)).0,
                    ControlFlow::Break(
                        MatchElement::Token | MatchElement::Line | MatchElement::File
                    )
                )
        );
        if allowed_fact || allowed_lexical {
            RegexTarget::Allowed
        } else {
            RegexTarget::Refused
        }
    };
    if matches!(guard.comparison, Comparison::Matches | Comparison::Excludes)
        && classify_regex_target(&guard.left) == RegexTarget::Refused
    {
        return Err(PatternFault::Element);
    }
    let mut stack = vec![&guard.left, &guard.right];
    while let Some(val) = stack.pop() {
        match val {
            MatchValue::CountMatches(inner, _) | MatchValue::DistinctMatches(inner, _) => {
                if classify_regex_target(inner) == RegexTarget::Refused {
                    return Err(PatternFault::Element);
                }
                stack.push(inner);
            }
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs)
            | MatchValue::Concat(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner)
            | MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner)) => {
                stack.push(inner);
            }
            MatchValue::Read(_, _)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Between(_, _)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(_, _)
            | MatchValue::ChildCount(_, _)
            | MatchValue::Path(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    Ok(())
}

/// Verify that an `OrBranches` group contains only scalar predicates.
pub(super) fn check_or_group(group: &OrBranches) -> Result<(), PatternFault> {
    let mut stack: Vec<&MatchValue> = group
        .0
        .iter()
        .flat_map(|branch| branch.iter())
        .flat_map(|cond| [&cond.left, &cond.right])
        .collect();
    while let Some(value) = stack.pop() {
        match value {
            MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::Path(_) => {
                return Err(PatternFault::Element);
            }
            MatchValue::Read(
                _,
                MatchProperty::Fact(
                    SyntaxProperty::FlowPath
                    | SyntaxProperty::PatternCharacter
                    | SyntaxProperty::PatternSequence
                    | SyntaxProperty::PatternReference
                    | SyntaxProperty::PatternIssue
                    | SyntaxProperty::PatternClass
                    | SyntaxProperty::BindingDeclaration
                    | SyntaxProperty::BindingTarget
                    | SyntaxProperty::DecorationItem
                    | SyntaxProperty::DecorationTarget
                    | SyntaxProperty::DecorationArguments,
                ),
            ) => return Err(PatternFault::Element),
            MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs)
            | MatchValue::Concat(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            MatchValue::StripPrefix(src, _)
            | MatchValue::StripSuffix(src, _)
            | MatchValue::Lower(src)
            | MatchValue::NaturalKey(src)
            | MatchValue::CharLen(src)
            | MatchValue::CountMatches(src, _)
            | MatchValue::DistinctMatches(src, _)
            | MatchValue::FirstInFile(src)
            | MatchValue::PrevInFile(src)
            | MatchValue::PriorCountInFile(src)
            | MatchValue::CountInFile(src) => {
                stack.push(src);
            }
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Read(_, _)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Between(_, _)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(_, _)
            | MatchValue::ChildCount(_, _) => {}
        }
    }
    Ok(())
}
