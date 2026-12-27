//! Pure span conversion, `jsonc_parser` options, and dialect validation helpers.

use super::types::{JsonInner, JsonNode, SourceText};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::JsonDialect;
use jsonc_parser::ast::Value;
use jsonc_parser::common::{Range, Ranged as _};
use jsonc_parser::{CollectOptions, CommentCollectionStrategy, ParseOptions, ScannerOptions};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, Flag, Offset};

/// Convert a `usize` byte offset into a saturating `Offset` shifted by `bom`.
#[inline]
pub(super) fn to_offset(byte_pos: usize, bom: Offset) -> Offset {
    let local = u32::try_from(byte_pos).unwrap_or(u32::MAX);
    Offset::from(u32::from(bom).saturating_add(local))
}

/// Raw `jsonc_parser` byte range paired with the file's leading BOM offset.
pub(super) struct RangeSpanSchema {
    /// Post-BOM byte range emitted by `jsonc_parser`.
    pub(super) range: Range,
    /// Byte length of the optional leading UTF-8 BOM.
    pub(super) bom: Offset,
}

impl From<RangeSpanSchema> for ByteSpan {
    fn from(schema: RangeSpanSchema) -> Self {
        Self {
            start: to_offset(schema.range.start, schema.bom),
            end: to_offset(schema.range.end, schema.bom),
        }
    }
}

/// Convert a `jsonc_parser::common::Range` into a `ByteSpan` shifted by `bom`.
#[inline]
pub(super) fn range_span(range: Range, bom: Offset) -> ByteSpan {
    ByteSpan::from(RangeSpanSchema { range, bom })
}

/// Compute `SiblingEdges` for an element at `index` inside a sequence of length `len`.
#[inline]
pub(super) const fn sibling_edges_at(index: usize, len: usize) -> SiblingEdges {
    let has_prev = index > 0_usize;
    let has_next = index.saturating_add(1_usize) < len;
    match (has_prev, has_next) {
        (false, false) => SiblingEdges::Neither,
        (false, true) => SiblingEdges::NoPrev,
        (true, false) => SiblingEdges::NoNext,
        (true, true) => SiblingEdges::Both,
    }
}

/// Resolve the AST `Node` kind of a `JsonNode`.
#[inline]
pub(super) const fn node_kind(node: JsonNode<'_>) -> Node {
    match node.inner {
        JsonInner::Root => Node::JsonText,
        JsonInner::Member(_) => Node::Member,
        JsonInner::PropName(_) => Node::String,
        JsonInner::Value(value) => match value {
            Value::Object(_) => Node::Object,
            Value::Array(_) => Node::Array,
            Value::StringLit(_) => Node::String,
            Value::NumberLit(_) => Node::Number,
            Value::BooleanLit(_) => Node::Boolean,
            Value::NullKeyword(_) => Node::Null,
        },
    }
}

/// Whether `node` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn is_leaf(node: JsonNode<'_>) -> Flag {
    match node.inner {
        JsonInner::PropName(_)
        | JsonInner::Value(
            Value::StringLit(_)
            | Value::NumberLit(_)
            | Value::BooleanLit(_)
            | Value::NullKeyword(_),
        ) => Flag::Raised,
        JsonInner::Root
        | JsonInner::Member(_)
        | JsonInner::Value(Value::Object(_) | Value::Array(_)) => Flag::Lowered,
    }
}

/// Half-open UTF-8 byte span of `node` in original file coordinates.
#[inline]
pub(super) fn node_span(node: JsonNode<'_>, bom: Offset, source_len: Offset) -> ByteSpan {
    match node.inner {
        JsonInner::Root => ByteSpan {
            start: Offset::from(0_u32),
            end: source_len,
        },
        JsonInner::Value(value) => range_span(value.range(), bom),
        JsonInner::Member(prop) => range_span(prop.range(), bom),
        JsonInner::PropName(name) => range_span(name.range(), bom),
    }
}

/// Build `jsonc_parser::ParseOptions` matching `dialect`.
pub(super) const fn parse_options(dialect: JsonDialect) -> ParseOptions {
    let allow_jsonc = matches!(dialect, JsonDialect::Jsonc);
    ParseOptions {
        allow_comments: allow_jsonc,
        allow_loose_object_property_names: false,
        allow_trailing_commas: allow_jsonc,
        allow_missing_commas: false,
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// Build `jsonc_parser::CollectOptions` performing zero eager token or comment capture.
pub(super) const fn collect_options() -> CollectOptions {
    CollectOptions {
        comments: CommentCollectionStrategy::Off,
        tokens: false,
    }
}

/// Build `jsonc_parser::ScannerOptions` matching RFC 8259 / JSONC lexical rules.
pub(super) const fn scanner_options() -> ScannerOptions {
    ScannerOptions {
        allow_single_quoted_strings: false,
        allow_hexadecimal_numbers: false,
        allow_unary_plus_numbers: false,
        allow_bare_decimal_point_numbers: false,
        allow_non_finite_numbers: false,
        allow_extended_string_escapes: false,
    }
}

/// Check all object property names for control characters and queue property values onto `stack`.
fn push_object_controls<'a>(
    properties: &'a [jsonc_parser::ast::ObjectProp<'a>],
    source: SourceText<'_>,
    bom: Offset,
    out: &mut Vec<ByteSpan>,
    stack: &mut Vec<&'a Value<'a>>,
) {
    for prop in properties {
        check_string_controls(prop.name.range(), source, bom, out);
        stack.push(&prop.value);
    }
}

/// Scan the parsed AST for unescaped ASCII control characters inside string literals.
pub(super) fn collect_control_char_errors(
    root: &Value<'_>,
    source: SourceText<'_>,
    bom: Offset,
    out: &mut Vec<ByteSpan>,
) {
    let mut stack = vec![root];
    while let Some(value) = stack.pop() {
        match value {
            Value::StringLit(lit) => check_string_controls(lit.range, source, bom, out),
            Value::Object(obj) => {
                push_object_controls(&obj.properties, source, bom, out, &mut stack);
            }
            Value::Array(arr) => stack.extend(arr.elements.iter()),
            Value::NumberLit(_) | Value::BooleanLit(_) | Value::NullKeyword(_) => {}
        }
    }
}

/// Record a diagnostic span if a raw string literal contains an unescaped ASCII control byte.
fn check_string_controls(
    range: Range,
    source: SourceText<'_>,
    bom: Offset,
    out: &mut Vec<ByteSpan>,
) {
    let raw = source.0.get(range.start..range.end).unwrap_or_default();
    if let Some(pos) = raw.bytes().position(|byte| byte < b' ') {
        let at = range.start.saturating_add(pos);
        out.push(ByteSpan {
            start: to_offset(at, bom),
            end: to_offset(at.saturating_add(1_usize), bom),
        });
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
