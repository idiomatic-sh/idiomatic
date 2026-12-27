//! Pure node-local and token-local Markdown syntax facts.

use super::super::types::{
    FactMiss, MdNodeRecord, MdSlice, MdSource, NumericFact, ReadCount, TextRange,
};
use crate::domain::fields::types::Field;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, Offset, SyntaxProperty};

/// Immutable capability contract for the Markdown `pulldown-cmark` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = [
        SyntaxProperty::StaticName,
        SyntaxProperty::StringDecoded,
        SyntaxProperty::QualifiedName,
        SyntaxProperty::NumericValue,
        SyntaxProperty::BindingReads,
    ]
    .into_iter()
    .collect::<SyntaxPropertyMask>();
    let token_properties = [SyntaxProperty::StaticName]
        .into_iter()
        .collect::<SyntaxPropertyMask>();
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    multi_valued_fields.insert(FieldCode::from(Field::Row));
    multi_valued_fields.insert(FieldCode::from(Field::Cell));
    multi_valued_fields.insert(FieldCode::from(Field::Item));
    ProviderCapabilities {
        supported_properties,
        token_properties,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
        escape_introducers: EscapeIntroducers::BackslashAndAmpersand,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Report whether `property` is supported by the Markdown syntax-tree provider.
#[inline]
pub(in super::super) const fn is_supported_property(property: SyntaxProperty) -> Flag {
    match property {
        SyntaxProperty::StaticName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::NumericValue
        | SyntaxProperty::BindingReads => Flag::Raised,
        SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericExact
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => Flag::Lowered,
    }
}

/// Resolve a supported `SyntaxProperty` from one `MdNodeRecord`.
pub(in super::super) fn node_fact(
    rec: &MdNodeRecord,
    text_buf: MdSlice<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    match property {
        SyntaxProperty::StaticName => read_text(rec.static_name, text_buf),
        SyntaxProperty::StringDecoded => read_text(rec.decoded_text, text_buf),
        SyntaxProperty::QualifiedName => read_text(rec.qualified_name, text_buf),
        SyntaxProperty::NumericValue => match rec.numeric_value {
            NumericFact::Absent => Err(FactMiss::Inapplicable),
            NumericFact::Value(val) => Ok(SyntaxValue::Number(val.into())),
        },
        SyntaxProperty::BindingReads => match rec.binding_reads {
            ReadCount::Absent => Err(FactMiss::Inapplicable),
            ReadCount::Count(count) => Ok(SyntaxValue::Number(count.into())),
        },
        SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericExact
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => Err(FactMiss::Inapplicable),
    }
}

/// Resolve a supported `SyntaxProperty` from one lexical `SyntaxToken`.
pub(in super::super) fn token_fact(
    token: SyntaxToken,
    source: MdSource<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property != SyntaxProperty::StaticName {
        return Err(FactMiss::Inapplicable);
    }
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let start = usize::try_from(u32::from(token.span.start))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let end = usize::try_from(u32::from(token.span.end))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    source
        .0
        .get(start..end)
        .map(|slice| SyntaxValue::Text(slice.into()))
        .ok_or(FactMiss::Inapplicable)
}

/// Zero-copy borrowed text resolution outcome for `with_fact_bytes`.
pub(in super::super) enum BorrowedMdFact<'a> {
    /// Property resolved directly to a borrowed UTF-8 text slice.
    Text(&'a str),
    /// Property resolved to a non-text value (`NumericValue` or `BindingReads`).
    NonText,
    /// Property is absent on this node.
    Absent,
}

/// Resolve a supported `SyntaxProperty` from one `MdNodeRecord` without allocating.
pub(in super::super) fn borrowed_node_fact<'a>(
    rec: &MdNodeRecord,
    text_buf: MdSlice<'a>,
    property: SyntaxProperty,
) -> BorrowedMdFact<'a> {
    match property {
        SyntaxProperty::StaticName => read_text_slice(rec.static_name, text_buf),
        SyntaxProperty::StringDecoded => read_text_slice(rec.decoded_text, text_buf),
        SyntaxProperty::QualifiedName => read_text_slice(rec.qualified_name, text_buf),
        SyntaxProperty::NumericValue => match rec.numeric_value {
            NumericFact::Absent => BorrowedMdFact::Absent,
            NumericFact::Value(_) => BorrowedMdFact::NonText,
        },
        SyntaxProperty::BindingReads => match rec.binding_reads {
            ReadCount::Absent => BorrowedMdFact::Absent,
            ReadCount::Count(_) => BorrowedMdFact::NonText,
        },
        SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericExact
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => BorrowedMdFact::Absent,
    }
}

/// Slice an interned `TextRange` out of `text_buf` as a zero-copy borrowed `&str`.
fn read_text_slice(range: TextRange, text_buf: MdSlice<'_>) -> BorrowedMdFact<'_> {
    let TextRange::Present { start, end } = range else {
        return BorrowedMdFact::Absent;
    };
    let start_idx = usize::try_from(start.0).unwrap_or(0_usize);
    let end_idx = usize::try_from(end.0).unwrap_or(0_usize);
    match text_buf.0.get(start_idx..end_idx) {
        Some(slice) => BorrowedMdFact::Text(slice),
        None => BorrowedMdFact::Absent,
    }
}

/// Slice an interned `TextRange` out of `text_buf`.
fn read_text(range: TextRange, text_buf: MdSlice<'_>) -> Result<SyntaxValue, FactMiss> {
    let TextRange::Present { start, end } = range else {
        return Err(FactMiss::Inapplicable);
    };
    let start_idx = usize::try_from(start.0).unwrap_or(0_usize);
    let end_idx = usize::try_from(end.0).unwrap_or(0_usize);
    text_buf
        .0
        .get(start_idx..end_idx)
        .map(|slice| SyntaxValue::Text(slice.into()))
        .ok_or(FactMiss::Inapplicable)
}
