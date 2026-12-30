//! Pure Go literal, static-name, expression-key, and expression-purity syntax facts on flat nodes.

use super::super::constants::{BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER};
use super::super::schemas;
use super::super::types::{
    DecodedByte, DecodedString, EscapedCodePoint, FactMiss, GoFactText, GoIntMagnitude,
    GoLocalName, GoNode, HexDigits, IdentSlice, NodeSlot, NumericBase, OctalEscape, SourceText,
};
use crate::domain::fields::types::Role;
use core::str::Chars;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatOrderValue, IntOrderInput, OrderSign, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, SyntaxProperty};
use ryo_parser::FlatNode;
use ryo_parser_go::{GoField, GoLexKind, GoLexToken, GoNodeKind, GoOperator, GoTokenKind};
use std::borrow::Cow;

/// Immutable capability contract for the pure-Rust Go syntax-tree adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        - SyntaxProperty::NumericSuffix
        - SyntaxProperty::NumericExact
        - SyntaxProperty::RangeStart
        - SyntaxProperty::RangeEnd
        - SyntaxProperty::DecorationTarget
        - SyntaxProperty::DecorationArguments
        - SyntaxProperty::DecorationItem
        - SyntaxProperty::BindingTarget
        - SyntaxProperty::ConstantKey
        - SyntaxProperty::FlowReachable
        - SyntaxProperty::FlowImplicitReturn
        - SyntaxProperty::FlowPath
        - SyntaxProperty::PatternStatus
        - SyntaxProperty::PatternFlags
        - SyntaxProperty::PatternCharacter
        - SyntaxProperty::PatternClass
        - SyntaxProperty::PatternSequence
        - SyntaxProperty::PatternIssue
        - SyntaxProperty::PatternReference;
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    multi_valued_fields |= FieldCode::from(Role::Name);
    multi_valued_fields |= FieldCode::from(Role::Type);
    ProviderCapabilities {
        supported_properties,
        token_properties: [SyntaxProperty::StaticName].into_iter().collect(),
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Supported,
    }
}

/// Resolve node-local Go literal, name, and expression facts directly from `&[FlatNode<GoNodeKind, GoField>]`.
#[inline]
pub(in super::super) fn node_local_fact(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    operators: &[GoOperator],
    tokens: &[GoLexToken],
    node: GoNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    match property {
        SyntaxProperty::StaticName => static_name(nodes, node, source),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => string_fact(nodes, node, source, property),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat => numeric_fact(nodes, node, source, property),
        SyntaxProperty::NumericOrder => numeric_order_fact(nodes, operators, node, source),
        SyntaxProperty::ExpressionKey => expression_key(nodes, tokens, node, source),
        SyntaxProperty::ExpressionPure => Ok(expression_pure(nodes, operators, node)),
        SyntaxProperty::NumericSuffix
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

/// Resolve `SyntaxProperty::StaticName` as borrowed-or-owned text without allocating on identifiers.
#[inline]
pub(in super::super) fn static_name_text<'a>(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
    source: SourceText<'a>,
) -> Result<GoFactText<'a>, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let kind = flat.kind();
    if matches!(
        kind,
        GoNodeKind::Identifier
            | GoNodeKind::FieldIdentifier
            | GoNodeKind::TypeIdentifier
            | GoNodeKind::PackageIdentifier
            | GoNodeKind::BlankIdentifier
            | GoNodeKind::LabelName
            | GoNodeKind::True
            | GoNodeKind::False
            | GoNodeKind::Nil
            | GoNodeKind::Iota
    ) {
        return Ok(GoFactText::Borrowed(IdentSlice(schemas::flat_text(
            flat, source,
        ))));
    }
    if matches!(
        kind,
        GoNodeKind::InterpretedStringLiteral | GoNodeKind::RawStringLiteral
    ) {
        let decoded = decode_go_string_cow(kind, IdentSlice(schemas::flat_text(flat, source)))?;
        return Ok(match decoded.0 {
            Cow::Borrowed(text) => GoFactText::Borrowed(IdentSlice(text)),
            Cow::Owned(text) => GoFactText::Owned(DecodedString(text)),
        });
    }
    Err(FactMiss::Inapplicable)
}

/// Resolve `SyntaxProperty::StringDecoded` as borrowed-or-owned text without allocating on unescaped strings.
#[inline]
pub(in super::super) fn string_decoded_text<'a>(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
    source: SourceText<'a>,
) -> Result<GoFactText<'a>, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let kind = flat.kind();
    if !matches!(
        kind,
        GoNodeKind::InterpretedStringLiteral | GoNodeKind::RawStringLiteral
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let decoded = decode_go_string_cow(kind, IdentSlice(schemas::flat_text(flat, source)))?;
    Ok(match decoded.0 {
        Cow::Borrowed(text) => GoFactText::Borrowed(IdentSlice(text)),
        Cow::Owned(text) => GoFactText::Owned(DecodedString(text)),
    })
}

/// Resolve `SyntaxProperty::NumericDigits` as a zero-copy source slice.
#[inline]
pub(in super::super) fn numeric_digits_text<'a>(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
    source: SourceText<'a>,
) -> Result<GoFactText<'a>, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    if !matches!(
        flat.kind(),
        GoNodeKind::IntLiteral | GoNodeKind::FloatLiteral
    ) {
        return Err(FactMiss::Inapplicable);
    }
    Ok(GoFactText::Borrowed(IdentSlice(schemas::flat_text(
        flat, source,
    ))))
}

/// Static identifier spelling or decoded string text carried directly by a Go AST node.
fn static_name(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let kind = flat.kind();
    let text = schemas::flat_text(flat, source);
    if matches!(
        kind,
        GoNodeKind::Identifier
            | GoNodeKind::FieldIdentifier
            | GoNodeKind::TypeIdentifier
            | GoNodeKind::PackageIdentifier
            | GoNodeKind::BlankIdentifier
            | GoNodeKind::LabelName
            | GoNodeKind::True
            | GoNodeKind::False
            | GoNodeKind::Nil
            | GoNodeKind::Iota
    ) {
        return Ok(SyntaxValue::Text(text.into()));
    }
    if matches!(
        kind,
        GoNodeKind::InterpretedStringLiteral | GoNodeKind::RawStringLiteral
    ) {
        return decode_go_string_cow(kind, IdentSlice(text))
            .map(|val| SyntaxValue::Text(val.0.as_ref().into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Decoded, raw, or escaped facts for Go interpreted (`"..."`) and raw (`` `...` ``) string literals.
fn string_fact(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let kind = flat.kind();
    if !matches!(
        kind,
        GoNodeKind::InterpretedStringLiteral | GoNodeKind::RawStringLiteral
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = IdentSlice(schemas::flat_text(flat, source));
    let is_raw = kind == GoNodeKind::RawStringLiteral;
    if property == SyntaxProperty::StringRaw {
        return Ok(SyntaxValue::Number(i64::from(is_raw).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        return Ok(SyntaxValue::Number(
            i64::from(!is_raw && raw.0.contains('\\')).into(),
        ));
    }
    decode_go_string_cow(kind, raw).map(|decoded| SyntaxValue::Text(decoded.0.as_ref().into()))
}

/// Decode a Go raw or interpreted string literal per the Go Language Specification, borrowing when unescaped.
pub(super) fn decode_go_string_cow<'a>(
    kind: GoNodeKind,
    raw: IdentSlice<'a>,
) -> Result<GoLocalName<'a>, FactMiss> {
    if kind == GoNodeKind::RawStringLiteral {
        let inner = raw
            .0
            .strip_prefix('`')
            .and_then(|rest| rest.strip_suffix('`'))
            .ok_or(FactMiss::Inapplicable)?;
        if !inner.as_bytes().contains(&b'\r') {
            return Ok(GoLocalName(Cow::Borrowed(inner)));
        }
        let mut out = String::with_capacity(inner.len());
        for ch in inner.chars() {
            if ch != '\r' {
                out.push(ch);
            }
        }
        return Ok(GoLocalName(Cow::Owned(out)));
    }
    if kind != GoNodeKind::InterpretedStringLiteral {
        return Err(FactMiss::Inapplicable);
    }
    let inner = raw
        .0
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or(FactMiss::Inapplicable)?;
    if !inner.as_bytes().contains(&b'\\') {
        return Ok(GoLocalName(Cow::Borrowed(inner)));
    }
    decode_interpreted_body(IdentSlice(inner)).map(|decoded| GoLocalName(Cow::Owned(decoded.0)))
}

/// Decode the interior of a Go double-quoted interpreted string literal.
fn decode_interpreted_body(inner: IdentSlice<'_>) -> Result<DecodedString, FactMiss> {
    let mut out = String::with_capacity(inner.0.len());
    let mut reader = EscapeReader(inner.0.chars());
    while let Some(ch) = reader.0.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let esc = reader.0.next().ok_or(FactMiss::Inapplicable)?;
        match esc {
            'a' => out.push('\x07'),
            'b' => out.push('\x08'),
            'f' => out.push('\x0c'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'v' => out.push('\x0b'),
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            'x' => {
                let code = reader.read_hex_digits(HexDigits(2_usize))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'u' => {
                let code = reader.read_hex_digits(HexDigits(4_usize))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'U' => {
                let code = reader.read_hex_digits(HexDigits(8_usize))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            first @ '0'..='7' => {
                let second = reader.0.next().ok_or(FactMiss::Inapplicable)?;
                let third = reader.0.next().ok_or(FactMiss::Inapplicable)?;
                let val = octal_byte(OctalEscape([first, second, third]))?;
                out.push(char::from(val.0));
            }
            _ => return Err(FactMiss::Inapplicable),
        }
    }
    Ok(DecodedString(out))
}

/// Stateful character cursor decoding Go escape sequences.
struct EscapeReader<'a>(Chars<'a>);

impl EscapeReader<'_> {
    /// Read `count` hexadecimal digits from the character cursor.
    fn read_hex_digits(&mut self, count: HexDigits) -> Result<EscapedCodePoint, FactMiss> {
        let mut acc = 0_u32;
        for _ in 0..count.0 {
            let digit = self
                .0
                .next()
                .and_then(|ch| ch.to_digit(16_u32))
                .ok_or(FactMiss::Inapplicable)?;
            acc = acc.saturating_mul(16_u32).saturating_add(digit);
        }
        Ok(EscapedCodePoint(acc))
    }
}

/// Decode a 3-digit Go octal escape `\NNN` into a byte.
fn octal_byte(escape: OctalEscape) -> Result<DecodedByte, FactMiss> {
    let [first, second, third] = escape.0;
    let d1 = first.to_digit(8_u32).ok_or(FactMiss::Inapplicable)?;
    let d2 = second.to_digit(8_u32).ok_or(FactMiss::Inapplicable)?;
    let d3 = third.to_digit(8_u32).ok_or(FactMiss::Inapplicable)?;
    let combined = d1 * 64_u32 + d2 * 8_u32 + d3;
    match u8::try_from(combined) {
        Ok(byte) => Ok(DecodedByte(byte)),
        Err(_) => Err(FactMiss::Overflow),
    }
}

/// Numeric literal facts for Go integer and floating-point literals.
fn numeric_fact(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let kind = flat.kind();
    if !matches!(kind, GoNodeKind::IntLiteral | GoNodeKind::FloatLiteral) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = IdentSlice(schemas::flat_text(flat, source));
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(kind == GoNodeKind::FloatLiteral).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.0.into()));
    }
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(go_numeric_radix(kind, raw).0.into()));
    }
    if property == SyntaxProperty::NumericValue {
        if kind != GoNodeKind::IntLiteral {
            return Err(FactMiss::Inapplicable);
        }
        let val = parse_go_int(raw)?;
        let Ok(signed) = i64::try_from(val.0) else {
            return Err(FactMiss::Overflow);
        };
        return Ok(SyntaxValue::Number(signed.into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Determine the numeric base of a Go integer or floating-point literal.
fn go_numeric_radix(kind: GoNodeKind, raw: IdentSlice<'_>) -> NumericBase {
    let text = raw.0;
    if text.starts_with(HEX_LOWER) || text.starts_with(HEX_UPPER) {
        NumericBase(16_i64)
    } else if text.starts_with(OCT_LOWER) || text.starts_with(OCT_UPPER) {
        NumericBase(8_i64)
    } else if text.starts_with(BIN_LOWER) || text.starts_with(BIN_UPPER) {
        NumericBase(2_i64)
    } else if kind == GoNodeKind::IntLiteral && text.len() > 1_usize && text.starts_with('0') {
        NumericBase(8_i64)
    } else {
        NumericBase(10_i64)
    }
}

/// Parse a Go integer literal (decimal, `0x`, `0o`, `0b`, or legacy octal `0...` with `_`).
fn parse_go_int(raw: IdentSlice<'_>) -> Result<GoIntMagnitude, FactMiss> {
    let text = raw.0;
    let (radix, body) = if let Some(rest) = text
        .strip_prefix(HEX_LOWER)
        .or_else(|| text.strip_prefix(HEX_UPPER))
    {
        (16_u32, rest)
    } else if let Some(rest) = text
        .strip_prefix(OCT_LOWER)
        .or_else(|| text.strip_prefix(OCT_UPPER))
    {
        (8_u32, rest)
    } else if let Some(rest) = text
        .strip_prefix(BIN_LOWER)
        .or_else(|| text.strip_prefix(BIN_UPPER))
    {
        (2_u32, rest)
    } else if text.len() > 1_usize && text.starts_with('0') {
        let rest = text.get(1_usize..).ok_or(FactMiss::Inapplicable)?;
        (8_u32, rest)
    } else {
        (10_u32, text)
    };
    let mut acc = 0_u128;
    let mut saw_digit = Flag::Lowered;
    for ch in body.chars() {
        if ch == '_' {
            continue;
        }
        let digit = ch.to_digit(radix).ok_or(FactMiss::Inapplicable)?;
        saw_digit = Flag::Raised;
        acc = acc
            .checked_mul(u128::from(radix))
            .and_then(|val| val.checked_add(u128::from(digit)))
            .ok_or(FactMiss::Overflow)?;
    }
    if saw_digit == Flag::Lowered {
        return Err(FactMiss::Inapplicable);
    }
    Ok(GoIntMagnitude(acc))
}

/// Lexicographically sortable numeric order key for Go integer/float literals (with optional unary signs).
fn numeric_order_fact(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    operators: &[GoOperator],
    mut node: GoNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let mut neg = Flag::Lowered;
    let (kind, flat) = loop {
        let idx = schemas::u32_to_usize(node.0);
        let flat = *nodes.get(idx).ok_or(FactMiss::Inapplicable)?;
        let kind = flat.kind();
        if kind != GoNodeKind::UnaryExpression {
            break (kind, flat);
        }
        match operators.get(idx) {
            Some(&GoOperator::Token(GoTokenKind::Sub)) => {
                neg = if neg == Flag::Raised {
                    Flag::Lowered
                } else {
                    Flag::Raised
                };
            }
            Some(&GoOperator::Token(GoTokenKind::Add)) => {}
            Some(&GoOperator::Token(_) | &GoOperator::None) | None => {
                return Err(FactMiss::Inapplicable);
            }
        }
        let NodeSlot::Present(operand) = schemas::child_by_field(nodes, node, GoField::Operand)
        else {
            return Err(FactMiss::Inapplicable);
        };
        node = operand;
    };
    let raw = IdentSlice(schemas::flat_text(flat, source));
    if kind == GoNodeKind::IntLiteral {
        let magnitude = parse_go_int(raw)?.0;
        return Ok(SyntaxValue::from(IntOrderInput {
            sign: if neg == Flag::Raised {
                OrderSign::Negative
            } else {
                OrderSign::NonNegative
            },
            magnitude: magnitude,
        }));
    }
    if kind == GoNodeKind::FloatLiteral {
        let cleaned: String = raw.0.chars().filter(|ch| *ch != '_').collect();
        let Ok(parsed) = cleaned.parse::<f64>() else {
            return Err(FactMiss::Inapplicable);
        };
        let signed = if neg == Flag::Raised { -parsed } else { parsed };
        return Ok(SyntaxValue::from(FloatOrderValue(signed)));
    }
    Err(FactMiss::Inapplicable)
}

/// Resolve `SyntaxProperty::ExpressionKey` as borrowed-or-owned text (zero-alloc on leaf nodes).
#[inline]
pub(in super::super) fn expression_key_text<'a>(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    tokens: &[GoLexToken],
    node: GoNode,
    source: SourceText<'a>,
) -> Result<GoFactText<'a>, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    if u32::from(flat.subtree_end()) == node.0.saturating_add(1_u32) {
        let leaf = schemas::flat_text(flat, source);
        if leaf.is_empty() {
            return Err(FactMiss::Inapplicable);
        }
        return Ok(GoFactText::Borrowed(IdentSlice(leaf)));
    }
    build_compound_expression_shape(flat, tokens, source).map(GoFactText::Owned)
}

/// Build the space-joined non-comment token shape for a non-leaf Go AST node.
fn build_compound_expression_shape(
    flat: FlatNode<GoNodeKind, GoField>,
    tokens: &[GoLexToken],
    source: SourceText<'_>,
) -> Result<DecodedString, FactMiss> {
    let flat_start = u32::from(flat.start());
    let flat_end = u32::from(flat.end());
    let mut shape = String::with_capacity(
        schemas::u32_to_usize(flat_end.saturating_sub(flat_start)).saturating_add(8_usize),
    );
    let first_idx = tokens.partition_point(|tok| u32::from(tok.start) < flat_start);
    if let Some(tail) = tokens.get(first_idx..) {
        for &tok in tail {
            let t_start = u32::from(tok.start);
            let t_end = u32::from(tok.end);
            if t_start >= flat_end {
                break;
            }
            if matches!(tok.kind, GoLexKind::AsiSemi | GoLexKind::Eof) || t_end > flat_end {
                continue;
            }
            let Some(text) = source
                .0
                .get(schemas::u32_to_usize(t_start)..schemas::u32_to_usize(t_end))
            else {
                continue;
            };
            if text.is_empty() {
                continue;
            }
            if !shape.is_empty() {
                shape.push(' ');
            }
            shape.push_str(text);
        }
    }
    if shape.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(DecodedString(shape))
}

/// Position-independent structural expression key built directly from pre-lexed non-comment tokens.
fn expression_key(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    tokens: &[GoLexToken],
    node: GoNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    if u32::from(flat.subtree_end()) == node.0.saturating_add(1_u32) {
        let leaf = schemas::flat_text(flat, source);
        if leaf.is_empty() {
            return Err(FactMiss::Inapplicable);
        }
        return Ok(SyntaxValue::Expression(ExpressionKey {
            shape: leaf.into(),
            literals: Box::new([]),
        }));
    }
    let shape = build_compound_expression_shape(flat, tokens, source)?;
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: shape.0.into_boxed_str(),
        literals: Box::new([]),
    }))
}

/// Whether `property` is supported by the pure-Rust Go syntax-tree adapter.
#[inline]
pub(in super::super) fn is_supported_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::StaticName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::ScopeId
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingDeclaration
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Resolve a token-level property owned by `owner` inside `source`.
pub(in super::super) fn token_fact_value(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    owner: GoNode,
    token: SyntaxToken,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    let owner_span = schemas::node_span(nodes, owner);
    if token.span.start < owner_span.start || token.span.end > owner_span.end {
        return Ok(SyntaxValue::Absent);
    }
    if property == SyntaxProperty::StaticName {
        let start = schemas::u32_to_usize(u32::from(token.span.start));
        let end = schemas::u32_to_usize(u32::from(token.span.end));
        match source.0.get(start..end) {
            Some(text) => Ok(SyntaxValue::Text(text.into())),
            None => Ok(SyntaxValue::Absent),
        }
    } else {
        Err(WalkError::Unsupported)
    }
}

/// Check linearly over `&nodes[idx..subtree_end]` whether evaluating `node` is side-effect-free.
fn expression_pure(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    operators: &[GoOperator],
    node: GoNode,
) -> SyntaxValue {
    let Some(&root_flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return SyntaxValue::Number(1_i64.into());
    };
    let end = schemas::u32_to_usize(u32::from(root_flat.subtree_end()));
    let mut idx = schemas::u32_to_usize(node.0);
    while idx < end {
        let Some(&flat) = nodes.get(idx) else {
            break;
        };
        let kind = flat.kind();
        if matches!(
            kind,
            GoNodeKind::CallExpression | GoNodeKind::SendStatement | GoNodeKind::ReceiveStatement
        ) {
            return SyntaxValue::Number(0_i64.into());
        }
        if kind == GoNodeKind::UnaryExpression
            && matches!(
                operators.get(idx),
                Some(&GoOperator::Token(GoTokenKind::Arrow))
            )
        {
            return SyntaxValue::Number(0_i64.into());
        }
        if kind == GoNodeKind::FuncLiteral {
            idx = schemas::u32_to_usize(u32::from(flat.subtree_end()));
            continue;
        }
        idx = idx.saturating_add(1_usize);
    }
    SyntaxValue::Number(1_i64.into())
}

/// Fast-path result for local text properties in `with_fact_bytes`.
pub(in super::super) enum FastFactText<'a> {
    /// Resolved borrowed or owned fact text.
    Found(GoFactText<'a>),
    /// Property is supported on this fast path and absent on this node.
    Absent,
    /// Delegate to `QualifiedName` or general `fact()`.
    Delegate,
}

/// Dispatch zero-copy local text properties (`StaticName`, `StringDecoded`, `NumericDigits`, `ExpressionKey`).
#[inline]
pub(in super::super) fn fast_fact_text<'a>(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    tokens: &[GoLexToken],
    node: GoNode,
    source: SourceText<'a>,
    property: SyntaxProperty,
) -> FastFactText<'a> {
    let res = if property == SyntaxProperty::StaticName {
        static_name_text(nodes, node, source)
    } else if property == SyntaxProperty::StringDecoded {
        string_decoded_text(nodes, node, source)
    } else if property == SyntaxProperty::NumericDigits {
        numeric_digits_text(nodes, node, source)
    } else if property == SyntaxProperty::ExpressionKey {
        expression_key_text(nodes, tokens, node, source)
    } else {
        return FastFactText::Delegate;
    };
    match res {
        Ok(text) => FastFactText::Found(text),
        Err(_) => FastFactText::Absent,
    }
}
