//! Representation boundaries used by the description contract.
use super::types::{HostRelationName, SuppressionKind, SyntaxProperty};
#[test]
fn an_owned_host_name_keeps_its_original_buffer() {
    let original = String::from("user-events");
    let bytes = original.as_ptr();
    let name = HostRelationName::from(original);
    assert_eq!(name.as_ref(), "user-events");
    let restored = String::from(name);
    assert_eq!(restored.as_ptr(), bytes);
}

#[test]
fn closed_structural_demands_are_compact_and_distinct() {
    let properties = [
        SyntaxProperty::ExpressionKey,
        SyntaxProperty::ExpressionPure,
        SyntaxProperty::NumericRadix,
        SyntaxProperty::NumericValue,
        SyntaxProperty::NumericDigits,
        SyntaxProperty::NumericSuffix,
        SyntaxProperty::NumericFloat,
        SyntaxProperty::NumericWidth,
        SyntaxProperty::RangeStart,
        SyntaxProperty::NumericOrder,
        SyntaxProperty::RangeEnd,
        SyntaxProperty::NumericFractionLength,
        SyntaxProperty::NumericIntegerLength,
        SyntaxProperty::NumericFractionGroup,
        SyntaxProperty::NumericIntegerGroup,
        SyntaxProperty::StaticName,
        SyntaxProperty::NumericExact,
        SyntaxProperty::StringDecoded,
        SyntaxProperty::StringRaw,
        SyntaxProperty::StringEscaped,
        SyntaxProperty::DecorationTarget,
        SyntaxProperty::DecorationArguments,
        SyntaxProperty::DecorationItem,
        SyntaxProperty::BindingId,
        SyntaxProperty::BindingKind,
        SyntaxProperty::BindingState,
        SyntaxProperty::BindingAccess,
        SyntaxProperty::BindingReads,
        SyntaxProperty::BindingWrites,
        SyntaxProperty::ScopeId,
        SyntaxProperty::FlowReachable,
        SyntaxProperty::FlowImplicitReturn,
        SyntaxProperty::FlowExit,
        SyntaxProperty::PatternStatus,
        SyntaxProperty::PatternFlags,
        SyntaxProperty::PatternCharacter,
        SyntaxProperty::PatternClass,
        SyntaxProperty::BindingDepth,
        SyntaxProperty::BindingValueReads,
        SyntaxProperty::BindingDeclaration,
        SyntaxProperty::FlowPath,
        SyntaxProperty::PatternSequence,
        SyntaxProperty::PatternIssue,
        SyntaxProperty::PatternReference,
        SyntaxProperty::BindingTarget,
    ];
    assert_eq!(size_of_val(&properties), properties.len());
    assert_eq!(size_of_val(&SuppressionKind::Attributes), 0);
}
