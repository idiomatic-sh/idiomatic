//! Pure Go literal, static-name, expression-key, and expression-purity syntax facts.

use super::super::constants::{
    BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER, OP_MINUS, OP_PLUS,
};
use super::super::schemas;
use super::super::types::{
    DecodedByte, DecodedString, EscapedCodePoint, FactMiss, GoGrammarTables, GoIntMagnitude,
    HexDigits, IdentSlice, MappedNode, NumericBase, OctalEscape, SourceText, TsChild, WalkStep,
};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use core::fmt::Write as _;
use core::str::Chars;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, SyntaxProperty};
use std::borrow::Cow;
use tree_sitter::Node as TsNode;

/// Immutable capability contract for the Go `tree-sitter-go` adapter.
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

/// Resolve node-local Go literal, name, and expression facts directly from `TsNode`.
#[inline]
pub(in super::super) fn node_local_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    match property {
        SyntaxProperty::StaticName => static_name(node, source, tables),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => string_fact(node, source, tables, property),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => numeric_fact(node, source, tables, property),
        SyntaxProperty::ExpressionKey => expression_key(node, source, tables),
        SyntaxProperty::ExpressionPure => Ok(expression_pure(node, tables)),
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

/// Inspect `SyntaxProperty::StaticName` as borrowed UTF-8 bytes without allocating on identifiers or unescaped strings.
#[inline]
pub(in super::super) fn with_static_name_bytes<R>(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    mut visit: impl FnMut(&[u8]) -> R,
) -> Result<R, FactMiss> {
    let MappedNode::Known(kind) = kind_of(node, tables) else {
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
        return Ok(visit(node_text(node, source).0.as_bytes()));
    }
    if matches!(
        kind,
        Node::InterpretedStringLiteral | Node::RawStringLiteral
    ) {
        let decoded = decode_go_string_cow(kind, node_text(node, source))?;
        return Ok(visit(decoded.as_bytes()));
    }
    Err(FactMiss::Inapplicable)
}

/// Inspect `SyntaxProperty::StringDecoded` as borrowed UTF-8 bytes without allocating on unescaped strings.
#[inline]
pub(in super::super) fn with_string_decoded_bytes<R>(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    mut visit: impl FnMut(&[u8]) -> R,
) -> Result<R, FactMiss> {
    let MappedNode::Known(kind) = kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(
        kind,
        Node::InterpretedStringLiteral | Node::RawStringLiteral
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let decoded = decode_go_string_cow(kind, node_text(node, source))?;
    Ok(visit(decoded.as_bytes()))
}

/// Inspect `SyntaxProperty::NumericDigits` as borrowed UTF-8 bytes directly from source.
#[inline]
pub(in super::super) fn with_numeric_digits_bytes<R>(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    mut visit: impl FnMut(&[u8]) -> R,
) -> Result<R, FactMiss> {
    let MappedNode::Known(kind) = kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(kind, Node::IntLiteral | Node::FloatLiteral) {
        return Err(FactMiss::Inapplicable);
    }
    Ok(visit(node_text(node, source).0.as_bytes()))
}

/// Extract the Go text slice for `node`.
#[inline]
fn node_text<'a>(node: TsNode<'_>, source: SourceText<'a>) -> IdentSlice<'a> {
    IdentSlice(
        source
            .0
            .get(node.start_byte()..node.end_byte())
            .unwrap_or_default(),
    )
}

/// Resolve `Node` kind of `ts_node` in O(1).
#[inline]
fn kind_of(node: TsNode<'_>, tables: &GoGrammarTables) -> MappedNode {
    match tables.node_by_id.get(usize::from(node.kind_id())) {
        Some(&mapped) => mapped,
        None => MappedNode::NotNode,
    }
}

/// Static identifier spelling or decoded string text carried directly by a Go AST node.
fn static_name(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    let MappedNode::Known(kind) = kind_of(node, tables) else {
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
        return Ok(SyntaxValue::Text(node_text(node, source).0.into()));
    }
    if matches!(
        kind,
        Node::InterpretedStringLiteral | Node::RawStringLiteral
    ) {
        return decode_go_string_cow(kind, node_text(node, source))
            .map(|val| SyntaxValue::Text(val.as_ref().into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Decoded, raw, or escaped facts for Go interpreted (`"..."`) and raw (`` `...` ``) string literals.
fn string_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let MappedNode::Known(kind) = kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(
        kind,
        Node::InterpretedStringLiteral | Node::RawStringLiteral
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = node_text(node, source);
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
        // Per Go spec: carriage return characters ('\r') inside raw string literals are discarded.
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
    let mut chars = inner.0.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let esc = chars.next().ok_or(FactMiss::Inapplicable)?;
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
                let code = read_hex_digits(&mut chars, HexDigits(2_usize))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'u' => {
                let code = read_hex_digits(&mut chars, HexDigits(4_usize))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'U' => {
                let code = read_hex_digits(&mut chars, HexDigits(8_usize))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            first @ '0'..='7' => {
                let second = chars.next().ok_or(FactMiss::Inapplicable)?;
                let third = chars.next().ok_or(FactMiss::Inapplicable)?;
                let val = octal_byte(OctalEscape([first, second, third]))?;
                out.push(char::from(val.0));
            }
            _ => return Err(FactMiss::Inapplicable),
        }
    }
    Ok(DecodedString(out))
}

/// Read `count` hexadecimal digits from `chars`.
fn read_hex_digits(chars: &mut Chars<'_>, count: HexDigits) -> Result<EscapedCodePoint, FactMiss> {
    let mut acc = 0_u32;
    for _ in 0..count.0 {
        let digit = chars
            .next()
            .and_then(|ch| ch.to_digit(16_u32))
            .ok_or(FactMiss::Inapplicable)?;
        acc = acc.saturating_mul(16_u32).saturating_add(digit);
    }
    Ok(EscapedCodePoint(acc))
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
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::NumericOrder {
        return numeric_order_fact(node, source, tables);
    }
    let MappedNode::Known(kind) = kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(kind, Node::IntLiteral | Node::FloatLiteral) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = node_text(node, source);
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
    mut node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    let mut neg = Flag::Lowered;
    let kind = loop {
        let MappedNode::Known(kind) = kind_of(node, tables) else {
            return Err(FactMiss::Inapplicable);
        };
        if kind != Node::UnaryExpression {
            break kind;
        }
        let TsChild::Present(op_node) = schemas::child_of(node, tables.fields.operator) else {
            return Err(FactMiss::Inapplicable);
        };
        let op = node_text(op_node, source).0;
        if op == OP_MINUS {
            neg = if neg == Flag::Raised {
                Flag::Lowered
            } else {
                Flag::Raised
            };
        } else if op != OP_PLUS {
            return Err(FactMiss::Inapplicable);
        } else {
            // Unary `+` preserves sign.
        }
        let TsChild::Present(operand) = schemas::child_of(node, tables.fields.operand) else {
            return Err(FactMiss::Inapplicable);
        };
        node = operand;
    };
    if kind == Node::IntLiteral {
        let magnitude = parse_go_int(node_text(node, source))?.0;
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
        let cleaned: String = node_text(node, source)
            .0
            .chars()
            .filter(|ch| *ch != '_')
            .collect();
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

/// Append non-comment leaf token text in preorder using a single `TreeCursor` (zero per-node cursor allocs).
fn push_expression_tokens(
    root: TsNode<'_>,
    source: SourceText<'_>,
    comment_id: u16,
    shape: &mut String,
) {
    let mut cursor = root.walk();
    let mut depth = 0_usize;
    let mut step = WalkStep::Descend;
    loop {
        if step == WalkStep::Advance {
            if depth == 0_usize {
                break;
            }
            if cursor.goto_next_sibling() {
                step = WalkStep::Descend;
                continue;
            }
            if !cursor.goto_parent() {
                break;
            }
            depth = depth.saturating_sub(1_usize);
            continue;
        }
        let node = cursor.node();
        if node.kind_id() != comment_id {
            if node.child_count() == 0_usize {
                if !shape.is_empty() {
                    shape.push(' ');
                }
                shape.push_str(node_text(node, source).0);
            } else if cursor.goto_first_child() {
                depth = depth.saturating_add(1_usize);
                continue;
            } else {
                // Node had no walkable children.
            }
        }
        step = WalkStep::Advance;
    }
}

/// Position-independent structural expression key built from non-comment tokens in preorder.
fn expression_key(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    let comment_id = tables.comment_kind_id.0;
    if node.kind_id() == comment_id {
        return Err(FactMiss::Inapplicable);
    }
    if node.child_count() == 0_usize {
        let leaf = node_text(node, source).0;
        if leaf.is_empty() {
            return Err(FactMiss::Inapplicable);
        }
        return Ok(SyntaxValue::Expression(ExpressionKey {
            shape: leaf.into(),
            literals: Box::new([]),
        }));
    }
    let mut shape = String::with_capacity(node.end_byte().saturating_sub(node.start_byte()));
    push_expression_tokens(node, source, comment_id, &mut shape);
    if shape.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: shape.into_boxed_str(),
        literals: Box::new([]),
    }))
}

/// Check iteratively whether evaluating `root` is free of side effects using one `TreeCursor`.
fn is_subtree_pure(
    root: TsNode<'_>,
    tables: &GoGrammarTables,
    comment_id: u16,
    arrow_id: u16,
) -> Flag {
    let mut cursor = root.walk();
    let mut depth = 0_usize;
    let mut step = WalkStep::Descend;
    loop {
        if step == WalkStep::Advance {
            if depth == 0_usize {
                return Flag::Raised;
            }
            if cursor.goto_next_sibling() {
                step = WalkStep::Descend;
                continue;
            }
            if !cursor.goto_parent() {
                return Flag::Raised;
            }
            depth = depth.saturating_sub(1_usize);
            continue;
        }
        let node = cursor.node();
        let mut descend = Flag::Lowered;
        if node.is_named()
            && node.kind_id() != comment_id
            && let MappedNode::Known(kind) = kind_of(node, tables)
        {
            if matches!(
                kind,
                Node::CallExpression | Node::SendStatement | Node::ReceiveStatement
            ) {
                return Flag::Lowered;
            }
            if kind == Node::UnaryExpression
                && let TsChild::Present(op) = schemas::child_of(node, tables.fields.operator)
                && op.kind_id() == arrow_id
            {
                return Flag::Lowered;
            }
            if kind != Node::FuncLiteral
                && !matches!(
                    tables.leaf_by_id.get(usize::from(node.kind_id())),
                    Some(&Flag::Raised)
                )
            {
                descend = Flag::Raised;
            }
        }
        if descend == Flag::Raised && cursor.goto_first_child() {
            depth = depth.saturating_add(1_usize);
            continue;
        }
        step = WalkStep::Advance;
    }
}

/// Whether evaluating a Go expression subtree is free of side effects.
fn expression_pure(node: TsNode<'_>, tables: &GoGrammarTables) -> SyntaxValue {
    let pure = is_subtree_pure(
        node,
        tables,
        tables.comment_kind_id.0,
        tables.arrow_kind_id.0,
    );
    SyntaxValue::Number(i64::from(pure == Flag::Raised).into())
}
