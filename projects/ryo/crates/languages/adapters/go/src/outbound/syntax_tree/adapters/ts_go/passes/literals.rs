//! Pure Go literal, static-name, expression-key, and expression-purity syntax facts on flat nodes.

use super::super::constants::{BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER};
use super::super::schemas;
use super::super::types::{
    DecodedByte, DecodedNodeKind, DecodedString, EscapedCodePoint, FactMiss, FlatGoNode,
    GoIntMagnitude, GoNode, HexDigits, IdentSlice, LexKind, LexToken, NodeSlot, NumericBase,
    OctalEscape, OpLookup, SourceText,
};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::fmt::Write as _;
use core::str::Chars;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, SyntaxProperty};
use std::borrow::Cow;

/// Immutable capability contract for the pure-Rust Go syntax-tree adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        .without(SyntaxProperty::NumericSuffix)
        .without(SyntaxProperty::NumericExact)
        .without(SyntaxProperty::RangeStart)
        .without(SyntaxProperty::RangeEnd)
        .without(SyntaxProperty::DecorationTarget)
        .without(SyntaxProperty::DecorationArguments)
        .without(SyntaxProperty::DecorationItem)
        .without(SyntaxProperty::BindingTarget)
        .without(SyntaxProperty::FlowReachable)
        .without(SyntaxProperty::FlowImplicitReturn)
        .without(SyntaxProperty::FlowPath)
        .without(SyntaxProperty::PatternStatus)
        .without(SyntaxProperty::PatternFlags)
        .without(SyntaxProperty::PatternCharacter)
        .without(SyntaxProperty::PatternClass)
        .without(SyntaxProperty::PatternSequence)
        .without(SyntaxProperty::PatternIssue)
        .without(SyntaxProperty::PatternReference);
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    multi_valued_fields.insert(FieldCode::from(Role::Name));
    multi_valued_fields.insert(FieldCode::from(Role::Type));
    ProviderCapabilities {
        supported_properties,
        token_properties: [SyntaxProperty::StaticName].into_iter().collect(),
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
    }
}

/// Resolve node-local Go literal, name, and expression facts directly from `&[FlatGoNode]`.
#[inline]
pub(in super::super) fn node_local_fact(
    nodes: &[FlatGoNode],
    tokens: &[LexToken],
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
        SyntaxProperty::NumericOrder => numeric_order_fact(nodes, node, source),
        SyntaxProperty::ExpressionKey => expression_key(nodes, tokens, node, source),
        SyntaxProperty::ExpressionPure => Ok(expression_pure(nodes, node)),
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

/// Inspect `SyntaxProperty::StaticName` as borrowed UTF-8 bytes without allocating on identifiers.
#[inline]
pub(in super::super) fn with_static_name_bytes<R>(
    nodes: &[FlatGoNode],
    node: GoNode,
    source: SourceText<'_>,
    mut visit: impl FnMut(&[u8]) -> R,
) -> Result<R, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let DecodedNodeKind::Known(kind) = schemas::decode_node(flat.kind_raw) else {
        return Err(FactMiss::Inapplicable);
    };
    if matches!(
        kind,
        Node::Identifier
            | Node::FieldIdentifier
            | Node::TypeIdentifier
            | Node::PackageIdentifier
            | Node::BlankIdentifier
            | Node::LabelName
            | Node::True
            | Node::False
            | Node::Nil
            | Node::Iota
    ) {
        return Ok(visit(schemas::flat_text(flat, source).as_bytes()));
    }
    if matches!(
        kind,
        Node::InterpretedStringLiteral | Node::RawStringLiteral
    ) {
        let decoded = decode_go_string_cow(kind, IdentSlice(schemas::flat_text(flat, source)))?;
        return Ok(visit(decoded.as_bytes()));
    }
    Err(FactMiss::Inapplicable)
}

/// Inspect `SyntaxProperty::StringDecoded` as borrowed UTF-8 bytes without allocating on unescaped strings.
#[inline]
pub(in super::super) fn with_string_decoded_bytes<R>(
    nodes: &[FlatGoNode],
    node: GoNode,
    source: SourceText<'_>,
    mut visit: impl FnMut(&[u8]) -> R,
) -> Result<R, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let DecodedNodeKind::Known(kind) = schemas::decode_node(flat.kind_raw) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(
        kind,
        Node::InterpretedStringLiteral | Node::RawStringLiteral
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let decoded = decode_go_string_cow(kind, IdentSlice(schemas::flat_text(flat, source)))?;
    Ok(visit(decoded.as_bytes()))
}

/// Inspect `SyntaxProperty::NumericDigits` as borrowed UTF-8 bytes directly from source.
#[inline]
pub(in super::super) fn with_numeric_digits_bytes<R>(
    nodes: &[FlatGoNode],
    node: GoNode,
    source: SourceText<'_>,
    mut visit: impl FnMut(&[u8]) -> R,
) -> Result<R, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let DecodedNodeKind::Known(kind) = schemas::decode_node(flat.kind_raw) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(kind, Node::IntLiteral | Node::FloatLiteral) {
        return Err(FactMiss::Inapplicable);
    }
    Ok(visit(schemas::flat_text(flat, source).as_bytes()))
}

/// Static identifier spelling or decoded string text carried directly by a Go AST node.
fn static_name(
    nodes: &[FlatGoNode],
    node: GoNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let DecodedNodeKind::Known(kind) = schemas::decode_node(flat.kind_raw) else {
        return Err(FactMiss::Inapplicable);
    };
    let text = schemas::flat_text(flat, source);
    if matches!(
        kind,
        Node::Identifier
            | Node::FieldIdentifier
            | Node::TypeIdentifier
            | Node::PackageIdentifier
            | Node::BlankIdentifier
            | Node::LabelName
            | Node::True
            | Node::False
            | Node::Nil
            | Node::Iota
    ) {
        return Ok(SyntaxValue::Text(text.into()));
    }
    if matches!(
        kind,
        Node::InterpretedStringLiteral | Node::RawStringLiteral
    ) {
        return decode_go_string_cow(kind, IdentSlice(text))
            .map(|val| SyntaxValue::Text(val.as_ref().into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Decoded, raw, or escaped facts for Go interpreted (`"..."`) and raw (`` `...` ``) string literals.
fn string_fact(
    nodes: &[FlatGoNode],
    node: GoNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let DecodedNodeKind::Known(kind) = schemas::decode_node(flat.kind_raw) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(
        kind,
        Node::InterpretedStringLiteral | Node::RawStringLiteral
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = IdentSlice(schemas::flat_text(flat, source));
    let is_raw = kind == Node::RawStringLiteral;
    if property == SyntaxProperty::StringRaw {
        return Ok(SyntaxValue::Number(i64::from(is_raw).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        return Ok(SyntaxValue::Number(
            i64::from(!is_raw && raw.0.contains('\\')).into(),
        ));
    }
    decode_go_string_cow(kind, raw).map(|decoded| SyntaxValue::Text(decoded.as_ref().into()))
}

/// Decode a Go raw or interpreted string literal per the Go Language Specification, borrowing when unescaped.
pub(super) fn decode_go_string_cow(
    kind: Node,
    raw: IdentSlice<'_>,
) -> Result<Cow<'_, str>, FactMiss> {
    if kind == Node::RawStringLiteral {
        let inner = raw
            .0
            .strip_prefix('`')
            .and_then(|rest| rest.strip_suffix('`'))
            .ok_or(FactMiss::Inapplicable)?;
        if !inner.as_bytes().contains(&b'\r') {
            return Ok(Cow::Borrowed(inner));
        }
        let mut out = String::with_capacity(inner.len());
        for ch in inner.chars() {
            if ch != '\r' {
                out.push(ch);
            }
        }
        return Ok(Cow::Owned(out));
    }
    if kind != Node::InterpretedStringLiteral {
        return Err(FactMiss::Inapplicable);
    }
    let inner = raw
        .0
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or(FactMiss::Inapplicable)?;
    if !inner.as_bytes().contains(&b'\\') {
        return Ok(Cow::Borrowed(inner));
    }
    decode_interpreted_body(IdentSlice(inner)).map(|decoded| Cow::Owned(decoded.0))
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
    nodes: &[FlatGoNode],
    node: GoNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    let DecodedNodeKind::Known(kind) = schemas::decode_node(flat.kind_raw) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(kind, Node::IntLiteral | Node::FloatLiteral) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = IdentSlice(schemas::flat_text(flat, source));
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(kind == Node::FloatLiteral).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.0.into()));
    }
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(go_numeric_radix(kind, raw).0.into()));
    }
    if property == SyntaxProperty::NumericValue {
        if kind != Node::IntLiteral {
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
fn go_numeric_radix(kind: Node, raw: IdentSlice<'_>) -> NumericBase {
    let text = raw.0;
    if text.starts_with(HEX_LOWER) || text.starts_with(HEX_UPPER) {
        NumericBase(16_i64)
    } else if text.starts_with(OCT_LOWER) || text.starts_with(OCT_UPPER) {
        NumericBase(8_i64)
    } else if text.starts_with(BIN_LOWER) || text.starts_with(BIN_UPPER) {
        NumericBase(2_i64)
    } else if kind == Node::IntLiteral && text.len() > 1_usize && text.starts_with('0') {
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
    nodes: &[FlatGoNode],
    mut node: GoNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let mut neg = Flag::Lowered;
    let (kind, flat) = loop {
        let flat = *nodes
            .get(schemas::u32_to_usize(node.0))
            .ok_or(FactMiss::Inapplicable)?;
        let DecodedNodeKind::Known(kind) = schemas::decode_node(flat.kind_raw) else {
            return Err(FactMiss::Inapplicable);
        };
        if kind != Node::UnaryExpression {
            break (kind, flat);
        }
        match schemas::decode_op(flat.op_raw) {
            OpLookup::Present(Token::Sub) => {
                neg = if neg == Flag::Raised {
                    Flag::Lowered
                } else {
                    Flag::Raised
                };
            }
            OpLookup::Present(Token::Add) => {}
            OpLookup::Present(_) | OpLookup::Absent => return Err(FactMiss::Inapplicable),
        }
        let NodeSlot::Present(operand) = schemas::child_by_role(nodes, node, Role::Operand) else {
            return Err(FactMiss::Inapplicable);
        };
        node = operand;
    };
    let raw = IdentSlice(schemas::flat_text(flat, source));
    if kind == Node::IntLiteral {
        let magnitude = parse_go_int(raw)?.0;
        let (tag, bits) = if neg == Flag::Raised && magnitude > 0_u128 {
            ('0', !magnitude)
        } else {
            ('1', magnitude)
        };
        let mut key = String::with_capacity(34_usize);
        if write!(key, "i{tag}{bits:032x}").is_err() {
            return Err(FactMiss::Overflow);
        }
        return Ok(SyntaxValue::Text(key.into()));
    }
    if kind == Node::FloatLiteral {
        let cleaned: String = raw.0.chars().filter(|ch| *ch != '_').collect();
        let Ok(parsed) = cleaned.parse::<f64>() else {
            return Err(FactMiss::Inapplicable);
        };
        if parsed.is_nan() {
            return Err(FactMiss::Inapplicable);
        }
        let signed = if neg == Flag::Raised { -parsed } else { parsed };
        let bits = signed.to_bits();
        let ordered = if (bits & (1_u64 << 63_u32)) != 0_u64 {
            !bits
        } else {
            bits ^ (1_u64 << 63_u32)
        };
        let mut key = String::with_capacity(17_usize);
        if write!(key, "f{ordered:016x}").is_err() {
            return Err(FactMiss::Overflow);
        }
        return Ok(SyntaxValue::Text(key.into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Position-independent structural expression key built directly from pre-lexed non-comment tokens.
fn expression_key(
    nodes: &[FlatGoNode],
    tokens: &[LexToken],
    node: GoNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let flat = *nodes
        .get(schemas::u32_to_usize(node.0))
        .ok_or(FactMiss::Inapplicable)?;
    if flat.subtree_end == node.0.saturating_add(1_u32) {
        let leaf = schemas::flat_text(flat, source);
        if leaf.is_empty() {
            return Err(FactMiss::Inapplicable);
        }
        return Ok(SyntaxValue::Expression(ExpressionKey {
            shape: leaf.into(),
            literals: Box::new([]),
        }));
    }
    let mut shape = String::with_capacity(
        schemas::u32_to_usize(flat.end.saturating_sub(flat.start)).saturating_add(8_usize),
    );
    let first_idx = tokens.partition_point(|tok| tok.start < flat.start);
    if let Some(tail) = tokens.get(first_idx..) {
        for &tok in tail {
            if tok.start >= flat.end {
                break;
            }
            if matches!(tok.kind, LexKind::AsiSemi | LexKind::Eof) || tok.end > flat.end {
                continue;
            }
            let Some(text) = source
                .0
                .get(schemas::u32_to_usize(tok.start)..schemas::u32_to_usize(tok.end))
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
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: shape.into_boxed_str(),
        literals: Box::new([]),
    }))
}

/// Check linearly over `&nodes[idx..subtree_end]` whether evaluating `node` is side-effect-free.
fn expression_pure(nodes: &[FlatGoNode], node: GoNode) -> SyntaxValue {
    let Some(&root_flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return SyntaxValue::Number(1_i64.into());
    };
    let end = schemas::u32_to_usize(root_flat.subtree_end);
    let mut idx = schemas::u32_to_usize(node.0);
    while idx < end {
        let Some(&flat) = nodes.get(idx) else {
            break;
        };
        if let DecodedNodeKind::Known(kind) = schemas::decode_node(flat.kind_raw) {
            if matches!(
                kind,
                Node::CallExpression | Node::SendStatement | Node::ReceiveStatement
            ) {
                return SyntaxValue::Number(0_i64.into());
            }
            if kind == Node::UnaryExpression
                && schemas::decode_op(flat.op_raw) == OpLookup::Present(Token::Arrow)
            {
                return SyntaxValue::Number(0_i64.into());
            }
            if kind == Node::FuncLiteral {
                idx = schemas::u32_to_usize(flat.subtree_end);
                continue;
            }
        }
        idx = idx.saturating_add(1_usize);
    }
    SyntaxValue::Number(1_i64.into())
}
