//! Representation boundaries used by the description contract.
use super::types::{HostRelationName, SuppressionKind, SyntaxProperty};
use strum::{EnumCount as _, IntoEnumIterator as _};

#[test]
fn an_owned_host_name_keeps_its_original_buffer() {
    let original = String::from("user-events");
    let bytes = original.as_ptr();
    let name = HostRelationName::from(original);
    assert_eq!(name.as_ref(), "user-events");
    let restored = String::from(name);
    assert_eq!(restored.as_ptr(), bytes);
}

/// Freeze the neutral, multi-language catalog. A single rule's policy must
/// remain in its query and cannot silently add a provider property.
#[test]
fn syntax_property_surface_is_frozen() {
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
        SyntaxProperty::QualifiedName,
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
    assert_eq!(SyntaxProperty::COUNT, 45);
    assert_eq!(SyntaxProperty::iter().collect::<Vec<_>>(), properties);
    assert_eq!(size_of_val(&properties), properties.len());
    assert_eq!(size_of_val(&SuppressionKind::Attributes), 0);
}
