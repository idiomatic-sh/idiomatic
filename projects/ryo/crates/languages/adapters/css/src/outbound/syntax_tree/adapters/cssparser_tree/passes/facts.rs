//! Pure CSS Syntax Level 3 node and lexical-token language facts.

use super::super::constants::{EMPTY_SUFFIX, PERCENT_SUFFIX};
use super::super::types::{
    CssFloat, CssInt, CssNodeRecord, CssSlice, CssSource, DecodedRange, FactMiss, NumericParts,
};
use super::expr_key;
use crate::domain::fields::types::Role;
use core::fmt::Write as _;
use cssparser::{Parser, Token};
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset, SyntaxProperty};

/// Resolve a pure CSS syntax property on a structural `CssNodeRecord`.
pub(in super::super) fn node_fact(
    record: &CssNodeRecord,
    decoded_text: CssSlice<'_>,
    source: CssSource<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    match property {
        SyntaxProperty::StaticName => match record.name {
            DecodedRange::Absent => Err(FactMiss::Inapplicable),
            DecodedRange::Present { start, end } => {
                let from = usize::try_from(start.0).unwrap_or(0);
                let to = usize::try_from(end.0).unwrap_or(0);
                decoded_text
                    .0
                    .get(from..to)
                    .map(|text| SyntaxValue::Text(text.into()))
                    .ok_or(FactMiss::Inapplicable)
            }
        },
        SyntaxProperty::ExpressionKey => expr_key::node_expression_key(record, source, bom),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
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

/// Borrow a zero-copy UTF-8 text slice for a node-local CSS syntax property when applicable.
pub(in super::super) fn borrowed_node_text<'a>(
    record: &CssNodeRecord,
    decoded_text: CssSlice<'a>,
    property: SyntaxProperty,
) -> Result<&'a str, FactMiss> {
    match property {
        SyntaxProperty::StaticName => match record.name {
            DecodedRange::Absent => Err(FactMiss::Inapplicable),
            DecodedRange::Present { start, end } => {
                let from = usize::try_from(start.0).unwrap_or(0);
                let to = usize::try_from(end.0).unwrap_or(0);
                decoded_text.0.get(from..to).ok_or(FactMiss::Inapplicable)
            }
        },
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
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

/// Immutable capability contract for the CSS `cssparser` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = [
        SyntaxProperty::StaticName,
        SyntaxProperty::ExpressionKey,
        SyntaxProperty::StringDecoded,
        SyntaxProperty::StringRaw,
        SyntaxProperty::StringEscaped,
        SyntaxProperty::NumericValue,
        SyntaxProperty::NumericFloat,
        SyntaxProperty::NumericDigits,
        SyntaxProperty::NumericSuffix,
        SyntaxProperty::NumericOrder,
    ]
    .into_iter()
    .collect::<SyntaxPropertyMask>();
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    multi_valued_fields.insert(FieldCode::from(Role::Value));
    ProviderCapabilities {
        supported_properties,
        token_properties: supported_properties,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
    }
}

/// Whether `property` is in the supported CSS language-fact capability set.
pub(in super::super) const fn is_supported_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::StaticName
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericOrder
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Resolve a pure CSS lexical fact on one direct `SyntaxToken`.
pub(in super::super) fn token_fact(
    token: SyntaxToken,
    source: CssSource<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let raw = span_slice(source, bom, token.span)?;
    let mut parser = Parser::new(raw.0);
    let Ok(parsed) = parser.next_including_whitespace_and_comments() else {
        return Err(FactMiss::Inapplicable);
    };
    match property {
        SyntaxProperty::StaticName => Ok(token_static_name(parsed, raw)),
        SyntaxProperty::StringDecoded => token_string_decoded(parsed),
        SyntaxProperty::StringRaw => token_string_raw(parsed),
        SyntaxProperty::StringEscaped => token_string_escaped(parsed, raw),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericOrder => token_numeric_fact(parsed, raw, property),
        SyntaxProperty::ExpressionKey => Ok(SyntaxValue::Expression(ExpressionKey {
            shape: raw.0.into(),
            literals: Vec::new().into_boxed_slice(),
        })),
        SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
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

/// Extract a borrowed slice of `source` for a file `ByteSpan`.
pub(super) fn span_slice(
    source: CssSource<'_>,
    bom: Offset,
    span: ByteSpan,
) -> Result<CssSlice<'_>, FactMiss> {
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0);
    let start = usize::try_from(u32::from(span.start))
        .unwrap_or(0)
        .saturating_sub(shift);
    let end = usize::try_from(u32::from(span.end))
        .unwrap_or(0)
        .saturating_sub(shift);
    source
        .0
        .get(start..end)
        .map(CssSlice)
        .ok_or(FactMiss::Inapplicable)
}

/// Decoded identifier, keyword, function, hash, string, or URL name of a token.
fn token_static_name(token: &Token<'_>, raw: CssSlice<'_>) -> SyntaxValue {
    match token {
        Token::Ident(name)
        | Token::AtKeyword(name)
        | Token::Function(name)
        | Token::Hash(name)
        | Token::IDHash(name)
        | Token::QuotedString(name)
        | Token::UnquotedUrl(name) => SyntaxValue::Text(name.as_ref().into()),
        Token::Delim(_)
        | Token::Number { .. }
        | Token::Percentage { .. }
        | Token::Dimension { .. }
        | Token::WhiteSpace(_)
        | Token::Comment(_)
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch
        | Token::CDO
        | Token::CDC
        | Token::ParenthesisBlock
        | Token::SquareBracketBlock
        | Token::CurlyBracketBlock
        | Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => SyntaxValue::Text(raw.0.into()),
    }
}

/// Decoded unescaped content of a CSS string, unquoted URL, or comment token.
fn token_string_decoded(token: &Token<'_>) -> Result<SyntaxValue, FactMiss> {
    match token {
        Token::QuotedString(text) | Token::UnquotedUrl(text) => {
            Ok(SyntaxValue::Text(text.as_ref().into()))
        }
        Token::Comment(body) => Ok(SyntaxValue::Text((*body).into())),
        Token::Ident(_)
        | Token::AtKeyword(_)
        | Token::Function(_)
        | Token::Hash(_)
        | Token::IDHash(_)
        | Token::Delim(_)
        | Token::Number { .. }
        | Token::Percentage { .. }
        | Token::Dimension { .. }
        | Token::WhiteSpace(_)
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch
        | Token::CDO
        | Token::CDC
        | Token::ParenthesisBlock
        | Token::SquareBracketBlock
        | Token::CurlyBracketBlock
        | Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => Err(FactMiss::Inapplicable),
    }
}

/// Raw-form indicator (`1` for unquoted URL, `0` for quoted CSS string).
fn token_string_raw(token: &Token<'_>) -> Result<SyntaxValue, FactMiss> {
    match token {
        Token::QuotedString(_) => Ok(SyntaxValue::Number(0_i64.into())),
        Token::UnquotedUrl(_) => Ok(SyntaxValue::Number(1_i64.into())),
        Token::Ident(_)
        | Token::AtKeyword(_)
        | Token::Function(_)
        | Token::Hash(_)
        | Token::IDHash(_)
        | Token::Delim(_)
        | Token::Number { .. }
        | Token::Percentage { .. }
        | Token::Dimension { .. }
        | Token::WhiteSpace(_)
        | Token::Comment(_)
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch
        | Token::CDO
        | Token::CDC
        | Token::ParenthesisBlock
        | Token::SquareBracketBlock
        | Token::CurlyBracketBlock
        | Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => Err(FactMiss::Inapplicable),
    }
}

/// Whether a quoted CSS string literal contains a backslash escape.
fn token_string_escaped(token: &Token<'_>, raw: CssSlice<'_>) -> Result<SyntaxValue, FactMiss> {
    match token {
        Token::QuotedString(_) => Ok(SyntaxValue::Number(i64::from(raw.0.contains('\\')).into())),
        Token::Ident(_)
        | Token::AtKeyword(_)
        | Token::Function(_)
        | Token::Hash(_)
        | Token::IDHash(_)
        | Token::UnquotedUrl(_)
        | Token::Delim(_)
        | Token::Number { .. }
        | Token::Percentage { .. }
        | Token::Dimension { .. }
        | Token::WhiteSpace(_)
        | Token::Comment(_)
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch
        | Token::CDO
        | Token::CDC
        | Token::ParenthesisBlock
        | Token::SquareBracketBlock
        | Token::CurlyBracketBlock
        | Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => Err(FactMiss::Inapplicable),
    }
}

/// Optional exact integer value extracted from a CSS numeric token.
enum IntValue {
    /// Numeric token has no exact integer value.
    Absent,
    /// Exact integer value decoded by `cssparser`.
    Exact(CssInt),
}

/// Extracted numeric fields from a CSS `<number-token>`, `<dimension-token>`, or `<percentage-token>`.
struct ExtractedNumber<'a> {
    /// Floating-point numeric value.
    value: CssFloat,
    /// Exact integer value when present.
    int_value: IntValue,
    /// Unit suffix (`""`, `"%"`, or dimension unit).
    suffix: CssSlice<'a>,
}

/// Extract numeric metadata from a CSS numeric token.
fn extract_numeric_token<'a>(token: &'a Token<'_>) -> Result<ExtractedNumber<'a>, FactMiss> {
    match token {
        Token::Number {
            value, int_value, ..
        } => Ok(ExtractedNumber {
            value: CssFloat(f64::from(*value)),
            int_value: int_value.map_or(IntValue::Absent, |val| IntValue::Exact(CssInt(val))),
            suffix: CssSlice(EMPTY_SUFFIX),
        }),
        Token::Dimension {
            value,
            int_value,
            unit,
            ..
        } => Ok(ExtractedNumber {
            value: CssFloat(f64::from(*value)),
            int_value: int_value.map_or(IntValue::Absent, |val| IntValue::Exact(CssInt(val))),
            suffix: CssSlice(unit.as_ref()),
        }),
        Token::Percentage {
            unit_value,
            int_value,
            ..
        } => Ok(ExtractedNumber {
            value: CssFloat(f64::from(*unit_value) * 100.0_f64),
            int_value: int_value.map_or(IntValue::Absent, |val| IntValue::Exact(CssInt(val))),
            suffix: CssSlice(PERCENT_SUFFIX),
        }),
        Token::Ident(_)
        | Token::AtKeyword(_)
        | Token::Function(_)
        | Token::Hash(_)
        | Token::IDHash(_)
        | Token::QuotedString(_)
        | Token::UnquotedUrl(_)
        | Token::Delim(_)
        | Token::WhiteSpace(_)
        | Token::Comment(_)
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch
        | Token::CDO
        | Token::CDC
        | Token::ParenthesisBlock
        | Token::SquareBracketBlock
        | Token::CurlyBracketBlock
        | Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => Err(FactMiss::Inapplicable),
    }
}

/// Numeric literal facts on CSS `<number-token>`, `<dimension-token>`, and `<percentage-token>`.
fn token_numeric_fact(
    token: &Token<'_>,
    raw: CssSlice<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let extracted = extract_numeric_token(token)?;
    let parts = split_numeric_parts(raw);
    match property {
        SyntaxProperty::NumericSuffix => Ok(SyntaxValue::Text(extracted.suffix.0.into())),
        SyntaxProperty::NumericDigits => Ok(SyntaxValue::Text(parts.digits.0.into())),
        SyntaxProperty::NumericFloat => Ok(SyntaxValue::Number(
            i64::from(parts.has_float_syntax == Flag::Raised).into(),
        )),
        SyntaxProperty::NumericValue => {
            if let IntValue::Exact(exact) = extracted.int_value {
                return Ok(SyntaxValue::Number(i64::from(exact.0).into()));
            }
            if extracted.value.0 == 0.0_f64 {
                return Ok(SyntaxValue::Number(0_i64.into()));
            }
            Err(FactMiss::Inapplicable)
        }
        SyntaxProperty::NumericOrder => encode_float_order(extracted.value),
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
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

/// Split the raw CSS numeric token prefix into digits and float flag.
fn split_numeric_parts(raw: CssSlice<'_>) -> NumericParts<'_> {
    let bytes = raw.0.as_bytes();
    let mut pos = 0_usize;
    if bytes.first().is_some_and(|&ch| ch == b'+' || ch == b'-') {
        pos += 1;
    }
    let digits_start = pos;
    while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
        pos += 1;
    }
    let mut has_float_syntax = Flag::Lowered;
    if bytes.get(pos) == Some(&b'.') {
        has_float_syntax = Flag::Raised;
        pos += 1;
        while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
    }
    if matches!(bytes.get(pos), Some(b'e' | b'E')) {
        let mut exp_pos = pos + 1;
        if matches!(bytes.get(exp_pos), Some(b'+' | b'-')) {
            exp_pos += 1;
        }
        let exp_digits_start = exp_pos;
        while bytes.get(exp_pos).is_some_and(u8::is_ascii_digit) {
            exp_pos += 1;
        }
        if exp_pos > exp_digits_start {
            has_float_syntax = Flag::Raised;
            pos = exp_pos;
        }
    }
    let mut digit_slice = "";
    if let Some(slice) = raw.0.get(digits_start..pos) {
        digit_slice = slice;
    }
    let digits = CssSlice(digit_slice);
    NumericParts {
        digits,
        has_float_syntax,
    }
}

/// Encode an IEEE-754 `f64` into a lexicographically sortable order key (normalizing `-0.0` to `+0.0`).
fn encode_float_order(value: CssFloat) -> Result<SyntaxValue, FactMiss> {
    if value.0.is_nan() {
        return Err(FactMiss::Inapplicable);
    }
    let normalized = if value.0 == 0.0_f64 { 0.0_f64 } else { value.0 };
    let bits = normalized.to_bits();
    let ordered = if (bits & (1_u64 << 63_u32)) != 0 {
        !bits
    } else {
        bits ^ (1_u64 << 63_u32)
    };
    let mut key = String::with_capacity(17);
    if write!(key, "f{ordered:016x}").is_err() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Text(key.into()))
}
