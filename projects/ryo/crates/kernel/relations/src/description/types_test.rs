//! Representation boundaries used by the description contract.
use super::types::{
    FieldMultiplicity, FlowOperator, HostRelationName, MultiValuedFields, PropertySupport,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SuppressionKind,
    SyntaxProperty, SyntaxPropertyMask, UnknownFlowOperator,
};
use ryo_tree::tree_read::types::FieldCode;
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
        SyntaxProperty::RangeStart,
        SyntaxProperty::NumericOrder,
        SyntaxProperty::RangeEnd,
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
        SyntaxProperty::ConstantKey,
    ];
    assert_eq!(SyntaxProperty::COUNT, 41);
    assert_eq!(SyntaxProperty::iter().collect::<Vec<_>>(), properties);
    assert_eq!(size_of_val(&properties), properties.len());
    assert_eq!(size_of_val(&SuppressionKind::Attributes), 0);
}

#[test]
fn provider_capabilities_and_flow_operator_contracts() {
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    assert_eq!(caps.static_name_raw_bytes, RawNameNormalization::Normalized);
    for prop in SyntaxProperty::iter() {
        assert_eq!(
            caps.supported_properties.support(prop),
            PropertySupport::Supported
        );
    }
    let restricted = SyntaxPropertyMask::ALL.without(SyntaxProperty::RangeStart);
    assert_eq!(
        restricted.support(SyntaxProperty::RangeStart),
        PropertySupport::Unsupported
    );
    assert_eq!(
        restricted.support(SyntaxProperty::StaticName),
        PropertySupport::Supported
    );
    let rebuilt: SyntaxPropertyMask = [SyntaxProperty::StaticName].into_iter().collect();
    assert_eq!(
        rebuilt,
        SyntaxPropertyMask::EMPTY.with(SyntaxProperty::StaticName)
    );

    let fields = MultiValuedFields::EMPTY.with(FieldCode::from(3_u16));
    assert_eq!(
        fields.multiplicity(FieldCode::from(3_u16)),
        FieldMultiplicity::Multiple
    );
    assert_eq!(
        fields.multiplicity(FieldCode::from(1_u16)),
        FieldMultiplicity::Single
    );
    let collected: MultiValuedFields = [FieldCode::from(7_u16)].into_iter().collect();
    assert_eq!(
        collected.multiplicity(FieldCode::from(7_u16)),
        FieldMultiplicity::Multiple
    );

    let mut bounded = MultiValuedFields::EMPTY;
    assert_eq!(bounded.try_insert(FieldCode::from(511_u16)), Ok(()));
    assert_eq!(
        bounded.multiplicity(FieldCode::from(511_u16)),
        FieldMultiplicity::Multiple
    );
    assert_eq!(
        bounded.try_insert(FieldCode::from(512_u16)),
        Err(FieldCode::from(512_u16))
    );
    assert_eq!(
        bounded.multiplicity(FieldCode::from(512_u16)),
        FieldMultiplicity::Multiple
    );

    assert_eq!(FlowOperator::parse("&&"), Ok(FlowOperator::LogicalAnd));
    assert_eq!(FlowOperator::from_spelling(""), Ok(FlowOperator::Absent));
    assert_eq!(FlowOperator::try_from("==="), Ok(FlowOperator::StrictEqual));
    assert_eq!(FlowOperator::parse("bogus"), Err(UnknownFlowOperator));
    assert_eq!(FlowOperator::LogicalAnd.as_str(), "&&");
    assert_eq!(FlowOperator::Absent.as_str(), "");
}

#[test]
#[should_panic(expected = "MultiValuedFields capacity (512) exceeded by field code 512")]
fn multi_valued_fields_insert_panics_at_capacity_bound() {
    let mut fields = MultiValuedFields::EMPTY;
    fields.insert(FieldCode::from(512_u16));
}
