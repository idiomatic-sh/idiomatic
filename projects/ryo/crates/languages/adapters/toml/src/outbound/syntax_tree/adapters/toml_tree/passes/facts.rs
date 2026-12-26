//! Pure node-local TOML literal, static-name, numeric, and expression-key facts.

use super::super::constants::DECIMAL_RADIX;
use super::super::schemas;
use super::super::types::{
    AstNode, BoolValue, FactMiss, NodeDetail, NodeLink, SourceText, StringForm, TomlNodeId,
    TomlTreeArena,
};
use crate::domain::nodes::types::Node;
use core::fmt::Write as _;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::{Offset, SyntaxProperty};

/// Resolve node-local TOML syntax facts directly from `arena`.
pub(in super::super) fn node_local_fact(
    arena: &TomlTreeArena,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let Some(node) = arena.nodes.get(usize::try_from(node_id.0).unwrap_or(0_usize)) else {
        return Err(FactMiss::Inapplicable);
    };
    match property {
        SyntaxProperty::StaticName => static_name(arena, *node, node_id, source, bom),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => string_fact(arena, *node, source, bom, property),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => numeric_fact(*node, source, bom, property),
        SyntaxProperty::ExpressionKey => expression_key(arena, *node, node_id, source, bom),
        SyntaxProperty::ExpressionPure => Ok(SyntaxValue::Number(1_i64.into())),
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

/// Static spelling of a TOML key, pair, table header, or scalar literal.
fn static_name(
    arena: &TomlTreeArena,
    node: AstNode,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
) -> Result<SyntaxValue, FactMiss> {
    match node.kind {
        Node::Table | Node::ArrayTable | Node::Pair => {
            let NodeLink::Node(key_id) = node.key_child else {
                return Err(FactMiss::Inapplicable);
            };
            let mut formatted = String::new();
            schemas::format_key(arena, key_id, &mut formatted);
            Ok(SyntaxValue::Text(formatted.into()))
        }
        Node::Key => {
            let mut formatted = String::new();
            schemas::format_key(arena, node_id, &mut formatted);
            Ok(SyntaxValue::Text(formatted.into()))
        }
        Node::KeySegment | Node::String => {
            let NodeDetail::String { decoded, .. } = node.detail else {
                return Err(FactMiss::Inapplicable);
            };
            Ok(SyntaxValue::Text(schemas::decoded_str(arena, decoded).into()))
        }
        Node::Boolean => {
            let word = match node.detail {
                NodeDetail::Boolean(BoolValue::True) => "true",
                NodeDetail::Boolean(BoolValue::False) => "false",
                NodeDetail::None
                | NodeDetail::String { .. }
                | NodeDetail::Integer { .. }
                | NodeDetail::Float
                | NodeDetail::Datetime => return Err(FactMiss::Inapplicable),
            };
            Ok(SyntaxValue::Text(word.into()))
        }
        Node::Integer | Node::Float | Node::Datetime => {
            let raw = schemas::raw_source_slice(source, node.span, bom);
            Ok(SyntaxValue::Text(raw.into()))
        }
        Node::Document | Node::Array | Node::InlineTable => Err(FactMiss::Inapplicable),
    }
}

/// Decoded, raw-literal, or escaped facts for TOML strings and key segments.
fn string_fact(
    arena: &TomlTreeArena,
    node: AstNode,
    source: SourceText<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let NodeDetail::String { form, decoded } = node.detail else {
        return Err(FactMiss::Inapplicable);
    };
    if property == SyntaxProperty::StringDecoded {
        return Ok(SyntaxValue::Text(schemas::decoded_str(arena, decoded).into()));
    }
    if property == SyntaxProperty::StringRaw {
        let is_raw = matches!(form, StringForm::Literal | StringForm::MlLiteral);
        return Ok(SyntaxValue::Number(i64::from(is_raw).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let is_escaped = matches!(form, StringForm::Basic | StringForm::MlBasic)
            && schemas::raw_source_slice(source, node.span, bom).contains('\\');
        return Ok(SyntaxValue::Number(i64::from(is_escaped).into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Numeric literal facts for TOML integer and floating-point literals.
fn numeric_fact(
    node: AstNode,
    source: SourceText<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let raw = schemas::raw_source_slice(source, node.span, bom);
    match node.detail {
        NodeDetail::Integer { radix, value } => {
            if property == SyntaxProperty::NumericRadix {
                return Ok(SyntaxValue::Number(i64::from(radix).into()));
            }
            if property == SyntaxProperty::NumericDigits {
                return Ok(SyntaxValue::Text(raw.into()));
            }
            if property == SyntaxProperty::NumericFloat {
                return Ok(SyntaxValue::Number(0_i64.into()));
            }
            if property == SyntaxProperty::NumericValue {
                return Ok(SyntaxValue::Number(value.into()));
            }
            if property == SyntaxProperty::NumericOrder {
                return integer_order_key(value);
            }
            Err(FactMiss::Inapplicable)
        }
        NodeDetail::Float => {
            if property == SyntaxProperty::NumericRadix {
                return Ok(SyntaxValue::Number(DECIMAL_RADIX.into()));
            }
            if property == SyntaxProperty::NumericDigits {
                return Ok(SyntaxValue::Text(raw.into()));
            }
            if property == SyntaxProperty::NumericFloat {
                return Ok(SyntaxValue::Number(1_i64.into()));
            }
            if property == SyntaxProperty::NumericOrder {
                return float_order_key(raw);
            }
            Err(FactMiss::Inapplicable)
        }
        NodeDetail::None
        | NodeDetail::String { .. }
        | NodeDetail::Boolean(_)
        | NodeDetail::Datetime => Err(FactMiss::Inapplicable),
    }
}

/// Build a lexicographically sortable key for a signed 64-bit integer.
fn integer_order_key(value: i64) -> Result<SyntaxValue, FactMiss> {
    let signed = i128::from(value);
    let magnitude = signed.unsigned_abs();
    let (tag, bits) = if signed < 0_i128 {
        ('0', !magnitude)
    } else {
        ('1', magnitude)
    };
    let mut key = String::with_capacity(34_usize);
    if write!(key, "i{tag}{bits:032x}").is_err() {
        return Err(FactMiss::Overflow);
    }
    Ok(SyntaxValue::Text(key.into()))
}

/// Build a lexicographically sortable IEEE-754 key for a TOML float literal.
fn float_order_key(raw: &str) -> Result<SyntaxValue, FactMiss> {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch != '_' {
            cleaned.push(ch);
        }
    }
    let parsed = cleaned.parse::<f64>().map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
        FactMiss::Inapplicable
    })?;
    if parsed.is_nan() {
        return Err(FactMiss::Inapplicable);
    }
    let bits = parsed.to_bits();
    let ordered = if (bits & (1_u64 << 63_u32)) != 0_u64 {
        !bits
    } else {
        bits ^ (1_u64 << 63_u32)
    };
    let mut key = String::with_capacity(17_usize);
    if write!(key, "f{ordered:016x}").is_err() {
        return Err(FactMiss::Overflow);
    }
    Ok(SyntaxValue::Text(key.into()))
}

/// Position-independent canonical TOML structural key for `ExpressionKey` comparison.
fn expression_key(
    arena: &TomlTreeArena,
    node: AstNode,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
) -> Result<SyntaxValue, FactMiss> {
    if matches!(node.kind, Node::Document | Node::Table | Node::ArrayTable) {
        return Err(FactMiss::Inapplicable);
    }
    let mut buf = String::new();
    write_canonical_node(arena, node_id, source, bom, &mut buf);
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: buf.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Serialize one AST subtree into a deterministic, whitespace-free canonical TOML key.
fn write_canonical_node(
    arena: &TomlTreeArena,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
    out: &mut String,
) {
    let Some(node) = arena.nodes.get(usize::try_from(node_id.0).unwrap_or(0_usize)) else {
        return;
    };
    match node.kind {
        Node::String | Node::KeySegment => {
            if let NodeDetail::String { decoded, .. } = node.detail {
                write_canonical_string(schemas::decoded_str(arena, decoded), out);
            }
        }
        Node::Integer => {
            if let NodeDetail::Integer { value, .. } = node.detail {
                out.push_str("i:");
                out.push_str(&value.to_string());
            }
        }
        Node::Float => {
            out.push_str("f:");
            out.push_str(schemas::raw_source_slice(source, node.span, bom));
        }
        Node::Boolean => match node.detail {
            NodeDetail::Boolean(BoolValue::True) => out.push_str("b:true"),
            NodeDetail::Boolean(BoolValue::False) => out.push_str("b:false"),
            NodeDetail::None
            | NodeDetail::String { .. }
            | NodeDetail::Integer { .. }
            | NodeDetail::Float
            | NodeDetail::Datetime => {}
        },
        Node::Datetime => {
            out.push_str("d:");
            out.push_str(schemas::raw_source_slice(source, node.span, bom));
        }
        Node::Key => {
            out.push_str("k:");
            schemas::format_key(arena, node_id, out);
        }
        Node::Pair => {
            if let NodeLink::Node(key_id) = node.key_child {
                schemas::format_key(arena, key_id, out);
            }
            out.push('=');
            if let NodeLink::Node(val_id) = node.value_child {
                write_canonical_node(arena, val_id, source, bom, out);
            }
        }
        Node::Array => {
            out.push('[');
            let mut cursor = node.first_child;
            let mut idx = 0_usize;
            while let NodeLink::Node(child_id) = cursor {
                if idx > 0_usize {
                    out.push(',');
                }
                write_canonical_node(arena, child_id, source, bom, out);
                idx = idx.saturating_add(1_usize);
                cursor = arena
                    .nodes
                    .get(usize::try_from(child_id.0).unwrap_or(0_usize))
                    .map_or(NodeLink::Absent, |child| child.next_sibling);
            }
            out.push(']');
        }
        Node::InlineTable => {
            out.push('{');
            let mut entries: Vec<(String, TomlNodeId)> = Vec::new();
            let mut cursor = node.first_child;
            while let NodeLink::Node(pair_id) = cursor {
                if let Some(pair) = arena
                    .nodes
                    .get(usize::try_from(pair_id.0).unwrap_or(0_usize))
                {
                    let mut key_buf = String::new();
                    if let NodeLink::Node(key_id) = pair.key_child {
                        schemas::format_key(arena, key_id, &mut key_buf);
                    }
                    entries.push((key_buf, pair_id));
                    cursor = pair.next_sibling;
                } else {
                    break;
                }
            }
            entries.sort_by(|lhs, rhs| lhs.0.cmp(&rhs.0).then_with(|| lhs.1.0.cmp(&rhs.1.0)));
            for (idx, (_, pair_id)) in entries.into_iter().enumerate() {
                if idx > 0_usize {
                    out.push(',');
                }
                write_canonical_node(arena, pair_id, source, bom, out);
            }
            out.push('}');
        }
        Node::Document | Node::Table | Node::ArrayTable => {}
    }
}

/// Append a quoted, escaped string into `out` so canonical keys never collide across types.
fn write_canonical_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
}
