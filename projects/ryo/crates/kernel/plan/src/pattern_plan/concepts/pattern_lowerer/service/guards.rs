//! Compile-time validation of bounded regex guards and scalar `or` groups.

use super::super::types::FactRegexEligibility;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchElement, MatchProperty, MatchValue, OrBranches,
    PatternFault, Series, StructuralMatch,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::table::types::Count;

/// Pre-index capture slot ordinals to their `MatchElement` class in one O(S) pass.
pub(super) fn index_slot_elements(root: &StructuralMatch) -> FxHashMap<Count, MatchElement> {
    let mut map = FxHashMap::with_hasher(FxBuildHasher);
    let mut stack = vec![root];
    while let Some(current) = stack.pop() {
        match current.capture {
            CaptureMode::Project => {
                map.extend([(Count(0), current.element)]);
            }
            CaptureMode::Operand(slot) => {
                map.extend([(slot, current.element)]);
            }
            CaptureMode::Local | CaptureMode::KeyOnly(_) => {}
        }
        stack.extend(current.edges.iter().rev().map(|edge| &edge.target));
    }
    map
}

/// Validate that a regex comparison or regex count only targets lexical tokens or bounded leaf string facts.
pub(super) fn check_regex_guard(
    slot_elements: &FxHashMap<Count, MatchElement>,
    guard: &MatchCondition,
) -> Result<(), PatternFault> {
    let mut check_targets = Vec::with_capacity(2_usize);
    if matches!(guard.comparison, Comparison::Matches | Comparison::Excludes) {
        check_targets.push(&guard.left);
    }
    let mut stack = vec![&guard.left, &guard.right];
    while let Some(val) = stack.pop() {
        match val {
            MatchValue::CountMatches(inner, _) | MatchValue::DistinctMatches(inner, _) => {
                check_targets.push(inner.as_ref());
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
    while let Some(value) = check_targets.pop() {
        if let MatchValue::Lower(inner)
        | MatchValue::NaturalKey(inner)
        | MatchValue::FirstInFile(inner)
        | MatchValue::PrevInFile(inner) = value
        {
            check_targets.push(inner.as_ref());
            continue;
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
                if fact_regex_eligibility(*prop) == FactRegexEligibility::Allowed
        );
        let allowed_lexical = matches!(
            value,
            MatchValue::Read(slot, MatchProperty::Text)
                if matches!(
                    slot_elements.get(slot),
                    Some(MatchElement::Token | MatchElement::Line | MatchElement::File)
                )
        );
        if !allowed_fact && !allowed_lexical {
            return Err(PatternFault::Element);
        }
    }
    Ok(())
}

/// Classify whether a syntax property produces bounded leaf strings eligible for regex predicates.
fn fact_regex_eligibility(property: SyntaxProperty) -> FactRegexEligibility {
    match property {
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix => FactRegexEligibility::Allowed,
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationArguments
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
        | SyntaxProperty::PatternClass
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => FactRegexEligibility::Refused,
    }
}

/// Validate that a `where (... or ...)` group contains only scalar predicates.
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
