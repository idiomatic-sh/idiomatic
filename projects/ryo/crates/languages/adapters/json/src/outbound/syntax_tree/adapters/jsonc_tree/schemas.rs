//! Pure span conversion, flat-node mapping, and scanner option helpers for `jsonc_tree`.

use super::types::{FlatField, FlatJsonNode, FlatKind, JsonNode};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
#[cfg(test)]
use crate::domain::syntax::types::JsonDialect;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use jsonc_parser::ScannerOptions;
use jsonc_parser::common::Range;
#[cfg(test)]
use jsonc_parser::{CollectOptions, CommentCollectionStrategy, ParseOptions};
#[cfg(test)]
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Convert a `usize` byte offset into a saturating `Offset` shifted by `bom`.
#[inline]
pub(super) fn to_offset(byte_pos: usize, bom: Offset) -> Offset {
    let local = u32::try_from(byte_pos).unwrap_or(u32::MAX);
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
    usize::try_from(value).unwrap_or(usize::MAX)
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

/// Convert compact `FlatKind` to domain `Node`.
#[inline]
pub(super) const fn flat_to_node(kind: FlatKind) -> Node {
    match kind {
        FlatKind::JsonText => Node::JsonText,
        FlatKind::Object => Node::Object,
        FlatKind::Member => Node::Member,
        FlatKind::Array => Node::Array,
        FlatKind::String => Node::String,
        FlatKind::Number => Node::Number,
        FlatKind::Boolean => Node::Boolean,
        FlatKind::Null => Node::Null,
    }
}

/// Convert compact `FlatKind` directly to vocabulary `KindBits`.
#[inline]
pub(super) fn flat_kind_bits(kind: FlatKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(flat_to_node(kind)))
}

/// Convert compact `FlatField` to vocabulary `FieldCode`.
#[inline]
pub(super) fn flat_field_code(field: FlatField) -> FieldCode {
    match field {
        FlatField::None => FieldCode::NO_FIELD,
        FlatField::Name => FieldCode::from(Field::Name),
        FlatField::Value => FieldCode::from(Field::Value),
    }
}

/// Whether `kind` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn flat_is_leaf(kind: FlatKind) -> Flag {
    match kind {
        FlatKind::String | FlatKind::Number | FlatKind::Boolean | FlatKind::Null => Flag::Raised,
        FlatKind::JsonText | FlatKind::Object | FlatKind::Member | FlatKind::Array => Flag::Lowered,
    }
}

/// Half-open UTF-8 byte span of `flat` in original file coordinates.
#[inline]
pub(super) const fn flat_node_span(
    flat: FlatJsonNode,
    bom: Offset,
    source_len: Offset,
) -> ByteSpan {
    if matches!(flat.kind, FlatKind::JsonText) {
        return ByteSpan {
            start: Offset(0_u32),
            end: source_len,
        };
    }
    ByteSpan {
        start: u32_to_offset(flat.start, bom),
        end: u32_to_offset(flat.end, bom),
    }
}

/// Half-open UTF-8 byte span of `node` in original file coordinates.
#[inline]
pub(super) fn node_span(
    nodes: &[FlatJsonNode],
    node: JsonNode,
    bom: Offset,
    source_len: Offset,
) -> ByteSpan {
    nodes.get(u32_to_usize(node.0)).map_or(
        ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(0_u32),
        },
        |&flat| flat_node_span(flat, bom, source_len),
    )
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
