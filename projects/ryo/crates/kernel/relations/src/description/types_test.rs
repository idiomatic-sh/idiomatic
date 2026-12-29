//! Representation boundaries used by the description contract.

use super::types::{
    BindingRootSupport, BindingTargetSource, ChildOrdinal, DirectiveSupport, EscapeIntroducers,
    FieldCode, FieldMultiplicity, FieldWord, FixedName, FlowOperator, GrammarClosure, KindBits,
    KindVocabulary, KindWord, LanguageName, MultiValuedFields, PropertyId, PropertySupport,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxAcceptance,
    SyntaxProperty, SyntaxPropertyMask, UnknownFlowOperator,
};
use strum::{EnumCount as _, IntoEnumIterator as _};

#[test]
fn language_name_keeps_its_original_buffer() {
    let original = String::from("demo-lang");
    let bytes = original.as_ptr();
    let name = LanguageName::from(original);
    assert_eq!(name.as_ref(), "demo-lang");
    let restored = String::from(name);
    assert_eq!(restored.as_ptr(), bytes);

    let vocab = KindVocabulary {
        grammar: vec![GrammarClosure {
            root: 0_u16,
            children: vec![1_u16],
            descendants: vec![1_u16],
        }],
        roots: vec![KindWord::from("root".to_owned())],
        language: LanguageName::from("demo".to_owned()),
        kinds: vec![KindWord::from("root".to_owned())],
        fields: vec![FieldWord::from("body".to_owned())],
        fixed: vec![FixedName::from("kw".to_owned())],
    };
    assert_eq!(vocab.grammar.len(), 1_usize);
    assert_eq!(vocab.roots.len(), 1_usize);
    assert_eq!(vocab.fields[0].as_ref(), "body");
    assert_eq!(vocab.fixed[0].as_ref(), "kw");
}

#[test]
fn syntax_codes_and_acceptance_round_trip() {
    assert_eq!(u16::from(FieldCode::NO_FIELD), 0_u16);
    assert_eq!(u16::from(FieldCode::from(42_u16)), 42_u16);
    assert_eq!(u16::from(KindBits::ZERO), 0_u16);
    assert_eq!(usize::from(KindBits::KIND_LIMIT), 1024_usize);
    assert_eq!(u16::from(KindBits::from(7_u16)), 7_u16);
    assert_eq!(u32::from(ChildOrdinal::from(11_u32)), 11_u32);
    assert_eq!(u16::from(PropertyId::from(3_u16)), 3_u16);
    assert_ne!(SyntaxAcceptance::Accepted, SyntaxAcceptance::Rejected);
    assert_ne!(SyntaxAcceptance::Rejected, SyntaxAcceptance::Undetermined);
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
    assert_eq!(SyntaxProperty::COUNT, 41_usize);
    assert_eq!(SyntaxProperty::ALL, properties);
    assert_eq!(SyntaxProperty::iter().collect::<Vec<_>>(), properties);
    assert_eq!(size_of_val(&properties), properties.len());
    let mut union_bits = 0_u64;
    for (idx, prop) in properties.iter().copied().enumerate() {
        let shift = u32::try_from(idx).unwrap_or(u32::MAX);
        let expected_bit = 1_u64 << shift;
        assert_eq!(
            SyntaxPropertyMask::bit(prop),
            expected_bit,
            "SyntaxProperty::{prop:?} bit index drifted from {idx}"
        );
        assert_eq!(
            union_bits & expected_bit,
            0_u64,
            "duplicate bit for {prop:?}"
        );
        union_bits |= expected_bit;
    }
    assert_eq!(union_bits, (1_u64 << 41_u32) - 1_u64);
}

#[test]
fn capability_enum_domains_are_closed() {
    let (EscapeIntroducers::None
    | EscapeIntroducers::UnicodeEscapeOnly
    | EscapeIntroducers::HexUnicodeOrLineJoin
    | EscapeIntroducers::Backslash
    | EscapeIntroducers::BackslashAndAmpersand
    | EscapeIntroducers::DoubledQuote) = EscapeIntroducers::None;
    let (BindingTargetSource::Verbatim | BindingTargetSource::MayBeSynthetic) =
        BindingTargetSource::Verbatim;
    let (DirectiveSupport::Unsupported | DirectiveSupport::ScopedAttributes) =
        DirectiveSupport::Unsupported;
    let (BindingRootSupport::Unsupported | BindingRootSupport::Supported) =
        BindingRootSupport::Unsupported;
    assert_ne!(EscapeIntroducers::None, EscapeIntroducers::Backslash);
    assert_ne!(
        EscapeIntroducers::UnicodeEscapeOnly,
        EscapeIntroducers::HexUnicodeOrLineJoin
    );
    assert_ne!(
        EscapeIntroducers::BackslashAndAmpersand,
        EscapeIntroducers::DoubledQuote
    );
    assert_ne!(
        BindingTargetSource::Verbatim,
        BindingTargetSource::MayBeSynthetic
    );
    assert_ne!(
        DirectiveSupport::Unsupported,
        DirectiveSupport::ScopedAttributes
    );
    assert_ne!(
        BindingRootSupport::Unsupported,
        BindingRootSupport::Supported
    );
}

#[test]
fn provider_capabilities_and_flow_operator_contracts() {
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::ScopedAttributes,
        binding_root_axis: BindingRootSupport::Supported,
    };
    assert_eq!(caps.static_name_raw_bytes, RawNameNormalization::Normalized);
    assert_eq!(caps.escape_introducers, EscapeIntroducers::Backslash);
    assert_eq!(caps.binding_target_source, BindingTargetSource::Verbatim);
    assert_eq!(caps.scoped_directives, DirectiveSupport::ScopedAttributes);
    assert_eq!(caps.binding_root_axis, BindingRootSupport::Supported);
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
