//! Pure YAML 1.2 scalar decoding, static-name, numeric, and expression-key facts.

use super::super::constants::{FACT_SCRATCH_RETAIN_BYTES, HEX_PREFIX, OCT_PREFIX};
use super::super::schemas;
use super::super::types::{FactMiss, MappedNode, ScalarText, SourceText, YamlGrammarTables};
use super::{expr_key, scalar};
use crate::domain::nodes::types::Node;
use core::cell::RefCell;
use core::fmt::Write as _;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_language::{Flag, SyntaxProperty};
use tree_sitter::Node as TsNode;

/// Resolve node-local YAML syntax facts directly from a `tree_sitter::Node`.
pub(in super::super) fn node_local_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::StaticName {
        static_name(node, source, tables)
    } else if matches!(
        property,
        SyntaxProperty::StringDecoded | SyntaxProperty::StringRaw | SyntaxProperty::StringEscaped
    ) {
        string_fact(node, source, tables, property)
    } else if matches!(
        property,
        SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder
    ) {
        numeric_fact(node, source, tables, property)
    } else if property == SyntaxProperty::ExpressionKey {
        expr_key::expression_key(node, source, tables)
    } else if property == SyntaxProperty::ExpressionPure {
        Ok(SyntaxValue::Number(1_i64.into()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Check whether `child` is a concrete non-anchor, non-tag value node.
#[inline]
fn value_child_match<'tree>(
    child: TsNode<'tree>,
    tables: &YamlGrammarTables,
) -> Result<(TsNode<'tree>, Node), FactMiss> {
    if child.is_named()
        && let MappedNode::Known(child_kind) = schemas::kind_of(child, tables)
        && !matches!(child_kind, Node::Anchor | Node::Tag)
    {
        return Ok((child, child_kind));
    }
    Err(FactMiss::Inapplicable)
}

/// Find the first named child of `node` that is not an `Anchor` or `Tag` without allocating a `TreeCursor` on common nodes.
#[inline]
fn first_value_child<'tree>(
    node: TsNode<'tree>,
    tables: &YamlGrammarTables,
) -> Result<(TsNode<'tree>, Node), FactMiss> {
    if let Some(child0) = node.named_child(0_u32) {
        if let Ok(found) = value_child_match(child0, tables) {
            return Ok(found);
        }
    } else {
        return Err(FactMiss::Inapplicable);
    }
    if let Some(child1) = node.named_child(1_u32) {
        if let Ok(found) = value_child_match(child1, tables) {
            return Ok(found);
        }
    } else {
        return Err(FactMiss::Inapplicable);
    }
    if let Some(child2) = node.named_child(2_u32) {
        if let Ok(found) = value_child_match(child2, tables) {
            return Ok(found);
        }
    } else {
        return Err(FactMiss::Inapplicable);
    }
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            if let Ok(found) = value_child_match(cursor.node(), tables) {
                return Ok(found);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    Err(FactMiss::Inapplicable)
}

/// Unwrap transparent YAML `block_node`, `flow_node`, and `plain_scalar` wrappers, returning `(node, kind)`.
#[inline]
pub(super) fn unwrap_value_node_with_kind<'tree>(
    mut node: TsNode<'tree>,
    tables: &YamlGrammarTables,
) -> Result<(TsNode<'tree>, Node), FactMiss> {
    let MappedNode::Known(mut kind) = schemas::kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    while matches!(kind, Node::BlockValue | Node::FlowValue | Node::PlainScalar) {
        let Ok((child, child_kind)) = first_value_child(node, tables) else {
            return Ok((node, kind));
        };
        node = child;
        kind = child_kind;
    }
    Ok((node, kind))
}

/// Borrow or decode a YAML scalar node whose `kind` is already resolved, avoiding `plain_scalar` descent.
#[inline]
fn decode_scalar_with_kind<'a>(
    mut node: TsNode<'_>,
    mut kind: Node,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
) -> Result<ScalarText<'a>, FactMiss> {
    while matches!(kind, Node::BlockValue | Node::FlowValue) {
        let Ok((child, child_kind)) = first_value_child(node, tables) else {
            return Err(FactMiss::Inapplicable);
        };
        node = child;
        kind = child_kind;
    }
    if matches!(
        kind,
        Node::PlainScalar
            | Node::StringScalar
            | Node::BooleanScalar
            | Node::NullScalar
            | Node::IntegerScalar
            | Node::FloatScalar
            | Node::TimestampScalar
    ) {
        let trimmed = schemas::node_text(node, source).trim_matches([' ', '\t', '\r', '\n']);
        return if scalar::plain_needs_folding(trimmed) == Flag::Raised {
            Ok(ScalarText::Owned(scalar::fold_plain_scalar(trimmed)))
        } else {
            Ok(ScalarText::Borrowed(trimmed))
        };
    }
    if kind == Node::DoubleQuoteScalar {
        let raw = schemas::node_text(node, source);
        let body = raw
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .ok_or(FactMiss::Inapplicable)?;
        return if body.as_bytes().contains(&b'\\') {
            scalar::decode_double_quoted(body).map(ScalarText::Owned)
        } else {
            Ok(ScalarText::Borrowed(body))
        };
    }
    if kind == Node::SingleQuoteScalar {
        let raw = schemas::node_text(node, source);
        let body = raw
            .strip_prefix('\'')
            .and_then(|rest| rest.strip_suffix('\''))
            .ok_or(FactMiss::Inapplicable)?;
        return if body.as_bytes().contains(&b'\'') {
            Ok(ScalarText::Owned(body.replace("''", "'")))
        } else {
            Ok(ScalarText::Borrowed(body))
        };
    }
    if kind == Node::BlockScalar {
        return Ok(ScalarText::Owned(scalar::decode_block_scalar(
            node, source, tables,
        )));
    }
    Err(FactMiss::Inapplicable)
}

/// Borrow or decode a YAML scalar node (including through `block_node` / `flow_node` / `plain_scalar` wrappers).
#[inline]
pub(super) fn decode_scalar<'a>(
    node: TsNode<'_>,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
) -> Result<ScalarText<'a>, FactMiss> {
    let MappedNode::Known(kind) = schemas::kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    decode_scalar_with_kind(node, kind, source, tables)
}

/// Fill the reusable scratch buffer without holding a `RefCell` borrow across `inspect`.
#[inline]
fn with_scratch_bytes<R>(
    scratch: &RefCell<String>,
    fill: impl FnOnce(&mut String) -> Result<(), FactMiss>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let mut buf = {
        let mut slot = scratch.borrow_mut();
        core::mem::take(&mut *slot)
    };
    buf.clear();
    let filled = fill(&mut buf);
    let outcome = match filled {
        Ok(()) => FactBytesMatch::Found(inspect(buf.as_bytes())),
        Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
    };
    shrink_fact_scratch(&mut buf);
    let mut slot = scratch.borrow_mut();
    if buf.capacity() >= slot.capacity() {
        *slot = buf;
    }
    outcome
}

/// Inspect a YAML scalar node's decoded UTF-8 bytes without holding a `RefCell` borrow across `inspect`.
#[inline]
fn inspect_scalar_with_kind<R>(
    mut node: TsNode<'_>,
    mut kind: Node,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    while matches!(kind, Node::BlockValue | Node::FlowValue) {
        let Ok((child, child_kind)) = first_value_child(node, tables) else {
            return FactBytesMatch::Absent;
        };
        node = child;
        kind = child_kind;
    }
    if matches!(
        kind,
        Node::PlainScalar
            | Node::StringScalar
            | Node::BooleanScalar
            | Node::NullScalar
            | Node::IntegerScalar
            | Node::FloatScalar
            | Node::TimestampScalar
    ) {
        let trimmed = schemas::node_text(node, source).trim_matches([' ', '\t', '\r', '\n']);
        if scalar::plain_needs_folding(trimmed) == Flag::Lowered {
            return FactBytesMatch::Found(inspect(trimmed.as_bytes()));
        }
        return with_scratch_bytes(
            scratch,
            |buf| {
                scalar::fold_plain_scalar_into(trimmed, buf);
                Ok(())
            },
            inspect,
        );
    }
    if kind == Node::DoubleQuoteScalar {
        let raw = schemas::node_text(node, source);
        let Some(body) = raw
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        else {
            return FactBytesMatch::Absent;
        };
        if !body.as_bytes().contains(&b'\\') {
            return FactBytesMatch::Found(inspect(body.as_bytes()));
        }
        return with_scratch_bytes(
            scratch,
            |buf| scalar::decode_double_quoted_into(body, buf),
            inspect,
        );
    }
    if kind == Node::SingleQuoteScalar {
        let raw = schemas::node_text(node, source);
        let Some(body) = raw
            .strip_prefix('\'')
            .and_then(|rest| rest.strip_suffix('\''))
        else {
            return FactBytesMatch::Absent;
        };
        if !body.as_bytes().contains(&b'\'') {
            return FactBytesMatch::Found(inspect(body.as_bytes()));
        }
        return with_scratch_bytes(
            scratch,
            |buf| {
                scalar::decode_single_quoted_into(body, buf);
                Ok(())
            },
            inspect,
        );
    }
    if kind == Node::BlockScalar {
        return with_scratch_bytes(
            scratch,
            |buf| {
                scalar::decode_block_scalar_into(node, source, tables, buf);
                Ok(())
            },
            inspect,
        );
    }
    FactBytesMatch::Absent
}

/// Cap reusable fact-decoding scratch capacity after inspecting a decoded YAML scalar.
#[inline]
fn shrink_fact_scratch(buf: &mut String) {
    if buf.capacity() > FACT_SCRATCH_RETAIN_BYTES {
        buf.clear();
        buf.shrink_to(FACT_SCRATCH_RETAIN_BYTES);
    }
}

/// Zero-alloc `with_fact_bytes` fast path for YAML `StaticName`.
#[inline]
pub(in super::super) fn with_static_name_bytes<R>(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let MappedNode::Known(kind) = schemas::kind_of(node, tables) else {
        return FactBytesMatch::Absent;
    };
    if matches!(kind, Node::BlockMappingPair | Node::FlowPair) {
        let Some(key_node) = node.child_by_field_id(tables.key_field_id) else {
            return FactBytesMatch::Absent;
        };
        let MappedNode::Known(key_kind) = schemas::kind_of(key_node, tables) else {
            return FactBytesMatch::Absent;
        };
        return inspect_scalar_with_kind(key_node, key_kind, source, tables, scratch, inspect);
    }
    if matches!(
        kind,
        Node::Anchor | Node::AnchorName | Node::Alias | Node::AliasName | Node::Tag
    ) {
        let raw = schemas::node_text(node, source);
        let stripped = raw
            .strip_prefix('&')
            .or_else(|| raw.strip_prefix('*'))
            .unwrap_or(raw);
        return FactBytesMatch::Found(inspect(stripped.as_bytes()));
    }
    inspect_scalar_with_kind(node, kind, source, tables, scratch, inspect)
}

/// Zero-alloc `with_fact_bytes` fast path for YAML `StringDecoded`.
#[inline]
pub(in super::super) fn with_string_decoded_bytes<R>(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    scratch: &RefCell<String>,
    inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Ok((inner, kind)) = unwrap_value_node_with_kind(node, tables) else {
        return FactBytesMatch::Absent;
    };
    if !matches!(
        kind,
        Node::DoubleQuoteScalar
            | Node::SingleQuoteScalar
            | Node::BlockScalar
            | Node::StringScalar
            | Node::TimestampScalar
            | Node::PlainScalar
    ) {
        return FactBytesMatch::Absent;
    }
    inspect_scalar_with_kind(inner, kind, source, tables, scratch, inspect)
}

/// Borrow or decode the static spelling of a YAML mapping pair key, scalar, anchor, alias, or tag.
#[inline]
pub(in super::super) fn static_name_text<'a>(
    node: TsNode<'_>,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
) -> Result<ScalarText<'a>, FactMiss> {
    let MappedNode::Known(kind) = schemas::kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    if matches!(kind, Node::BlockMappingPair | Node::FlowPair) {
        let key_node = node
            .child_by_field_id(tables.key_field_id)
            .ok_or(FactMiss::Inapplicable)?;
        let MappedNode::Known(key_kind) = schemas::kind_of(key_node, tables) else {
            return Err(FactMiss::Inapplicable);
        };
        return decode_scalar_with_kind(key_node, key_kind, source, tables);
    }
    if matches!(
        kind,
        Node::Anchor | Node::AnchorName | Node::Alias | Node::AliasName | Node::Tag
    ) {
        let raw = schemas::node_text(node, source);
        let stripped = raw
            .strip_prefix('&')
            .or_else(|| raw.strip_prefix('*'))
            .unwrap_or(raw);
        return Ok(ScalarText::Borrowed(stripped));
    }
    decode_scalar_with_kind(node, kind, source, tables)
}

/// Static spelling of a YAML mapping pair key, scalar, anchor, alias, or tag.
fn static_name(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    static_name_text(node, source, tables).map(ScalarText::into_syntax_value)
}

/// Borrow trimmed numeric digits for zero-copy `NumericDigits` queries.
#[inline]
pub(in super::super) fn numeric_digits_str<'a>(
    node: TsNode<'_>,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
) -> Result<&'a str, FactMiss> {
    let (inner, kind) = unwrap_value_node_with_kind(node, tables)?;
    if !matches!(kind, Node::IntegerScalar | Node::FloatScalar) {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::node_text(inner, source).trim())
}

/// Decoded, raw, or escaped facts for YAML scalar strings.
fn string_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let (inner, kind) = unwrap_value_node_with_kind(node, tables)?;
    if !matches!(
        kind,
        Node::DoubleQuoteScalar
            | Node::SingleQuoteScalar
            | Node::BlockScalar
            | Node::StringScalar
            | Node::TimestampScalar
            | Node::PlainScalar
    ) {
        return Err(FactMiss::Inapplicable);
    }
    if property == SyntaxProperty::StringRaw {
        let is_raw = !matches!(kind, Node::DoubleQuoteScalar);
        return Ok(SyntaxValue::Number(i64::from(is_raw).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let raw = schemas::node_text(inner, source);
        let has_escape = if kind == Node::DoubleQuoteScalar {
            raw.contains('\\')
        } else if kind == Node::SingleQuoteScalar {
            raw.strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
                .is_some_and(|body| body.contains("''"))
        } else {
            false
        };
        return Ok(SyntaxValue::Number(i64::from(has_escape).into()));
    }
    decode_scalar_with_kind(inner, kind, source, tables).map(ScalarText::into_syntax_value)
}

/// Numeric literal facts for YAML 1.2 integer and float scalars.
fn numeric_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let (inner, kind) = unwrap_value_node_with_kind(node, tables)?;
    if !matches!(kind, Node::IntegerScalar | Node::FloatScalar) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::node_text(inner, source).trim();
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(kind == Node::FloatScalar).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if property == SyntaxProperty::NumericRadix {
        let radix = if raw.starts_with(HEX_PREFIX) {
            16_i64
        } else if raw.starts_with(OCT_PREFIX) {
            8_i64
        } else {
            10_i64
        };
        return Ok(SyntaxValue::Number(radix.into()));
    }
    if property == SyntaxProperty::NumericValue {
        if kind != Node::IntegerScalar {
            return Err(FactMiss::Inapplicable);
        }
        let parsed = parse_yaml_int(raw)?;
        return Ok(SyntaxValue::Number(parsed.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order_key(kind, raw);
    }
    Err(FactMiss::Inapplicable)
}

/// Parse a YAML 1.2 integer scalar (decimal, `0x`, `0o`, optional sign).
fn parse_yaml_int(raw: &str) -> Result<i64, FactMiss> {
    if let Some(hex) = raw.strip_prefix(HEX_PREFIX) {
        return i64::from_str_radix(hex, 16_u32).map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        });
    }
    if let Some(oct) = raw.strip_prefix(OCT_PREFIX) {
        return i64::from_str_radix(oct, 8_u32).map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        });
    }
    raw.parse::<i64>().map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
        FactMiss::Overflow
    })
}

/// Build a lexicographically sortable numeric key for a YAML numeric scalar.
fn numeric_order_key(kind: Node, raw: &str) -> Result<SyntaxValue, FactMiss> {
    if kind == Node::IntegerScalar {
        let signed = i128::from(parse_yaml_int(raw)?);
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
        return Ok(SyntaxValue::Text(key.into()));
    }
    let parsed = raw.parse::<f64>().map_err(|err| {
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
