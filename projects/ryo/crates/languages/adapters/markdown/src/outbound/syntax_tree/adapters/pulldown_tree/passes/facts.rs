//! Pure node-local and token-local Markdown syntax facts.

use super::super::types::{
    FactMiss, MdNodeRecord, MdSlice, MdSource, NumericFact, ReadCount, TextRange,
};
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
use ryo_language::{Flag, Offset, SyntaxProperty};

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
