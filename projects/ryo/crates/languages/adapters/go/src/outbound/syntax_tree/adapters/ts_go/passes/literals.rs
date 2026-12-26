//! Pure Go literal, static-name, expression-key, and expression-purity syntax facts.

use super::super::constants::{
    BIN_LOWER, BIN_UPPER, FIELD_OPERAND, FIELD_OPERATOR, HEX_LOWER, HEX_UPPER, OCT_LOWER,
    OCT_UPPER, OP_ARROW, OP_MINUS, OP_PLUS,
};
use super::super::types::{
    DecodedByte, DecodedString, EscapedCodePoint, FactMiss, GoGrammarTables, GoIntMagnitude,
    HexDigits, IdentSlice, MappedNode, NumericBase, OctalEscape, SourceText,
};
use crate::domain::nodes::types::Node;
use core::fmt::Write as _;
use core::str::Chars;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::{Flag, SyntaxProperty};
use tree_sitter::Node as TsNode;

/// Resolve node-local Go literal, name, and expression facts directly from `TsNode`.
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
        return decode_go_string(kind, node_text(node, source))
            .map(|val| SyntaxValue::Text(val.0.into()));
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
    decode_go_string(kind, raw).map(|decoded| SyntaxValue::Text(decoded.0.into()))
}

/// Decode a Go raw or interpreted string literal per the Go Language Specification.
pub(super) fn decode_go_string(
    kind: Node,
    raw: IdentSlice<'_>,
) -> Result<DecodedString, FactMiss> {
    if kind == Node::RawStringLiteral {
        let inner = raw
            .0
            .strip_prefix('`')
            .and_then(|rest| rest.strip_suffix('`'))
            .ok_or(FactMiss::Inapplicable)?;
        // Per Go spec: carriage return characters ('\r') inside raw string literals are discarded.
        let mut out = String::with_capacity(inner.len());
        for ch in inner.chars() {
            if ch != '\r' {
                out.push(ch);
            }
        }
        return Ok(DecodedString(out));
    }
    if kind != Node::InterpretedStringLiteral {
        return Err(FactMiss::Inapplicable);
    }
    let inner = raw
        .0
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or(FactMiss::Inapplicable)?;
    decode_interpreted_body(IdentSlice(inner))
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
                let code = read_hex_digits(&mut chars, HexDigits(2))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'u' => {
                let code = read_hex_digits(&mut chars, HexDigits(4))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'U' => {
                let code = read_hex_digits(&mut chars, HexDigits(8))?;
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
            .and_then(|ch| ch.to_digit(16))
            .ok_or(FactMiss::Inapplicable)?;
        acc = acc.saturating_mul(16).saturating_add(digit);
    }
    Ok(EscapedCodePoint(acc))
}

/// Decode a 3-digit Go octal escape `\NNN` into a byte.
fn octal_byte(escape: OctalEscape) -> Result<DecodedByte, FactMiss> {
    let [first, second, third] = escape.0;
    let d1 = first.to_digit(8).ok_or(FactMiss::Inapplicable)?;
    let d2 = second.to_digit(8).ok_or(FactMiss::Inapplicable)?;
    let d3 = third.to_digit(8).ok_or(FactMiss::Inapplicable)?;
    let combined = d1 * 64 + d2 * 8 + d3;
    u8::try_from(combined)
        .map(DecodedByte)
        .map_err(|_err| FactMiss::Overflow)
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
        let signed = i64::try_from(val.0).map_err(|_err| FactMiss::Overflow)?;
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
    } else if kind == Node::IntLiteral && text.len() > 1 && text.starts_with('0') {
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
    } else if text.len() > 1 && text.starts_with('0') {
        let rest = text.get(1..).ok_or(FactMiss::Inapplicable)?;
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
    loop {
        let MappedNode::Known(kind) = kind_of(node, tables) else {
            return Err(FactMiss::Inapplicable);
        };
        if kind == Node::UnaryExpression {
            let op_node = node
                .child_by_field_name(FIELD_OPERATOR)
                .ok_or(FactMiss::Inapplicable)?;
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
            node = node
                .child_by_field_name(FIELD_OPERAND)
                .ok_or(FactMiss::Inapplicable)?;
            continue;
        }
        if kind == Node::IntLiteral {
            let magnitude = parse_go_int(node_text(node, source))?.0;
            let (tag, bits) = if neg == Flag::Raised && magnitude > 0 {
                ('0', !magnitude)
            } else {
                ('1', magnitude)
            };
            let mut key = String::with_capacity(34);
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
            let parsed: f64 = cleaned.parse().map_err(|_err| FactMiss::Inapplicable)?;
            if parsed.is_nan() {
                return Err(FactMiss::Inapplicable);
            }
            let signed = if neg == Flag::Raised { -parsed } else { parsed };
            let bits = signed.to_bits();
            let ordered = if (bits & (1_u64 << 63)) != 0 {
                !bits
            } else {
                bits ^ (1_u64 << 63)
            };
            let mut key = String::with_capacity(17);
            if write!(key, "f{ordered:016x}").is_err() {
                return Err(FactMiss::Overflow);
            }
            return Ok(SyntaxValue::Text(key.into()));
        }
        return Err(FactMiss::Inapplicable);
    }
}

/// Position-independent structural expression key built from non-comment tokens in preorder.
fn expression_key(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    let mut shape = String::new();
    let comment_id = tables.comment_kind_id.0;
    let mut stack = vec![node];
    while let Some(curr) = stack.pop() {
        if curr.kind_id() == comment_id {
            continue;
        }
        if curr.child_count() == 0 {
            if !shape.is_empty() {
                shape.push(' ');
            }
            shape.push_str(node_text(curr, source).0);
            continue;
        }
        let mut cursor = curr.walk();
        let children: Vec<TsNode<'_>> = curr.children(&mut cursor).collect();
        for child in children.into_iter().rev() {
            stack.push(child);
        }
    }
    if shape.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: shape.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Whether evaluating a Go expression subtree is free of side effects.
fn expression_pure(node: TsNode<'_>, tables: &GoGrammarTables) -> SyntaxValue {
    let mut stack = vec![node];
    let comment_id = tables.comment_kind_id.0;
    while let Some(curr) = stack.pop() {
        if curr.kind_id() == comment_id {
            continue;
        }
        let MappedNode::Known(kind) = kind_of(curr, tables) else {
            continue;
        };
        if matches!(
            kind,
            Node::CallExpression | Node::SendStatement | Node::ReceiveStatement
        ) {
            return SyntaxValue::Number(0_i64.into());
        }
        if kind == Node::UnaryExpression
            && curr
                .child_by_field_name(FIELD_OPERATOR)
                .is_some_and(|op| op.kind() == OP_ARROW)
        {
            return SyntaxValue::Number(0_i64.into());
        }
        if kind == Node::FuncLiteral {
            // Evaluating a function literal creates a closure value without running its body.
            continue;
        }
        let mut cursor = curr.walk();
        for child in curr.named_children(&mut cursor) {
            stack.push(child);
        }
    }
    SyntaxValue::Number(1_i64.into())
}
