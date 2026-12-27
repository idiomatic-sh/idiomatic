//! Pure span conversion, flat-node mapping, and scanner option helpers for `jsonc_tree`.

use super::types::JsonNode;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
#[cfg(test)]
use crate::domain::syntax::types::JsonDialect;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use jsonc_parser::ScannerOptions;
use jsonc_parser::common::Range;
#[cfg(test)]
use jsonc_parser::{CollectOptions, CommentCollectionStrategy, ParseOptions};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::{
    FlatNode, LeafClass, ParseError, SiblingPosition, SourceOffset, checked_node_index,
    checked_offset, offset_to_usize,
};
use ryo_parser_json::{JsonField, JsonNodeKind};

/// Convert a `usize` byte offset into an `Offset` shifted by `bom`.
#[inline]
pub(super) fn to_offset(byte_pos: usize, bom: Offset) -> Offset {
    let local = match checked_offset(byte_pos) {
        Ok(offset) => u32::from(offset),
        Err(error) => {
            debug_assert_eq!(
                error,
                ParseError::EmptyTree,
                "byte offset exceeded u32::MAX"
            );
            u32::MAX
        }
    };
    Offset::from(u32::from(bom).saturating_add(local))
}

/// Convert a `u32` post-BOM byte offset into a saturating `Offset` shifted by `bom`.
#[inline]
pub(super) const fn u32_to_offset(byte_pos: u32, bom: Offset) -> Offset {
    Offset(bom.0.saturating_add(byte_pos))
}

/// Convert a `u32` node index or byte offset into `usize`.
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    match offset_to_usize(SourceOffset::from(value)) {
        Ok(wide) => wide,
        Err(error) => {
            debug_assert_eq!(
                error,
                ParseError::EmptyTree,
                "u32 offset exceeded usize::MAX"
            );
            usize::MAX
        }
    }
}

/// Convert a `usize` preorder node index into `u32`.
#[inline]
pub(super) fn usize_to_u32(value: usize) -> u32 {
    match checked_node_index(value) {
        Ok(index) => u32::from(index),
        Err(error) => {
            debug_assert_eq!(
                error,
                ParseError::EmptyTree,
                "node index exceeded u32::MAX - 1"
            );
            u32::MAX
        }
    }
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

/// Convert a standalone parser error into a BOM-shifted diagnostic `ByteSpan`.
#[inline]
pub(super) const fn parse_error_span(error: ParseError, bom: Offset) -> ByteSpan {
    match error {
        ParseError::Syntax { start, end, .. } => ByteSpan {
            start: u32_to_offset(start, bom),
            end: u32_to_offset(end, bom),
        },
        ParseError::SourceTooLarge { .. }
        | ParseError::NodeIndexOverflow { .. }
        | ParseError::UnbalancedBuilderFrame { .. }
        | ParseError::UnclosedBuilderFrames { .. }
        | ParseError::EmptyTree
        | ParseError::InvalidTree(_) => ByteSpan {
            start: bom,
            end: bom,
        },
    }
}

/// Map standalone [`SiblingPosition`] to `ryo_language` [`SiblingEdges`].
#[inline]
pub(super) const fn sibling_edges(position: SiblingPosition) -> SiblingEdges {
    match position {
        SiblingPosition::Only => SiblingEdges::Neither,
        SiblingPosition::First => SiblingEdges::NoPrev,
        SiblingPosition::Middle => SiblingEdges::Both,
        SiblingPosition::Last => SiblingEdges::NoNext,
    }
}

/// Compute `SiblingEdges` for an element at `index` inside a sequence of length `len`.
#[cfg(test)]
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

/// Convert compact [`JsonNodeKind`] to domain [`Node`].
#[inline]
pub(super) const fn flat_to_node(kind: JsonNodeKind) -> Node {
    match kind {
        JsonNodeKind::JsonText => Node::JsonText,
        JsonNodeKind::Object => Node::Object,
        JsonNodeKind::Member => Node::Member,
        JsonNodeKind::Array => Node::Array,
        JsonNodeKind::String | JsonNodeKind::EscapedString => Node::String,
        JsonNodeKind::Number => Node::Number,
        JsonNodeKind::Boolean => Node::Boolean,
        JsonNodeKind::Null => Node::Null,
    }
}

/// Convert compact [`JsonNodeKind`] directly to vocabulary [`KindBits`].
#[inline]
pub(super) fn flat_kind_bits(kind: JsonNodeKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(flat_to_node(kind)))
}

/// Convert compact [`JsonField`] to vocabulary [`FieldCode`].
#[inline]
pub(super) fn flat_field_code(field: JsonField) -> FieldCode {
    match field {
        JsonField::None => FieldCode::NO_FIELD,
        JsonField::Name => FieldCode::from(Field::Name),
        JsonField::Value => FieldCode::from(Field::Value),
    }
}

/// Whether `kind` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn flat_is_leaf(kind: JsonNodeKind) -> Flag {
    match kind.leaf_class() {
        LeafClass::Leaf => Flag::Raised,
        LeafClass::Branch => Flag::Lowered,
    }
}

/// Half-open UTF-8 byte span of `flat` in original file coordinates.
#[inline]
pub(super) fn flat_node_span(
    flat: FlatNode<JsonNodeKind, JsonField>,
    bom: Offset,
    source_len: Offset,
) -> ByteSpan {
    if matches!(flat.kind(), JsonNodeKind::JsonText) {
        return ByteSpan {
            start: Offset(0_u32),
            end: source_len,
        };
    }
    ByteSpan {
        start: u32_to_offset(u32::from(flat.start()), bom),
        end: u32_to_offset(u32::from(flat.end()), bom),
    }
}

/// Half-open UTF-8 byte span of `node` in original file coordinates.
#[inline]
pub(super) fn node_span(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    bom: Offset,
    source_len: Offset,
) -> ByteSpan {
    if let Some(&flat) = nodes.get(u32_to_usize(node.0)) {
        flat_node_span(flat, bom, source_len)
    } else {
        ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(0_u32),
        }
    }
}

/// Build `jsonc_parser::ParseOptions` matching `dialect`.
#[cfg(test)]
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
#[cfg(test)]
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

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
