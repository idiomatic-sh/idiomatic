//! Pure TOML span conversion, classification, storage reset, and canonical key helpers.

use super::constants::{ARENA_RETAIN_NODES, ARENA_RETAIN_TEXT_BYTES};
use super::types::{
    AstNode, IntegerRadixKind, NodeDetail, NodeLink, SourceText, StringForm, TextSlice, TomlNodeId,
    TomlTreeArena, TomlTreeStorage,
};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, Flag, Offset};
use toml_parser::decoder::{Encoding, IntegerRadix};
use toml_parser::{Raw, Span};

/// Convert a `usize` byte offset into a saturating `Offset` shifted by `bom`.
#[inline]
pub(super) fn to_offset(byte_pos: usize, bom: Offset) -> Offset {
    let local = u32::try_from(byte_pos).unwrap_or(u32::MAX);
    Offset::from(u32::from(bom).saturating_add(local))
}

/// Convert a `toml_parser::Span` into a `ByteSpan` shifted by `bom`.
#[inline]
pub(super) fn span_to_bytes(span: Span, bom: Offset) -> ByteSpan {
    ByteSpan {
        start: to_offset(span.start(), bom),
        end: to_offset(span.end(), bom),
    }
}

/// Whether `kind` is a terminal AST leaf production with zero child productions.
#[inline]
pub(super) const fn is_leaf_kind(kind: Node) -> Flag {
    match kind {
        Node::KeySegment
        | Node::String
        | Node::Integer
        | Node::Float
        | Node::Boolean
        | Node::Datetime => Flag::Raised,
        Node::Document
        | Node::Table
        | Node::ArrayTable
        | Node::Pair
        | Node::Key
        | Node::Array
        | Node::InlineTable => Flag::Lowered,
    }
}

/// Compute O(1) sibling boundary edges from an arena node's prev/next links.
#[inline]
pub(super) const fn sibling_edges_of(node: AstNode) -> SiblingEdges {
    match (node.prev_sibling, node.next_sibling) {
        (NodeLink::Absent, NodeLink::Absent) => SiblingEdges::Neither,
        (NodeLink::Absent, NodeLink::Node(_)) => SiblingEdges::NoPrev,
        (NodeLink::Node(_), NodeLink::Absent) => SiblingEdges::NoNext,
        (NodeLink::Node(_), NodeLink::Node(_)) => SiblingEdges::Both,
    }
}

/// Wire schema wrapper converting `toml_parser::decoder::Encoding` into `StringForm`.
#[derive(Clone, Copy, Debug)]
struct EncodingSchema(Encoding);

impl From<EncodingSchema> for StringForm {
    fn from(schema: EncodingSchema) -> Self {
        match schema.0 {
            Encoding::BasicString => Self::Basic,
            Encoding::LiteralString => Self::Literal,
            Encoding::MlBasicString => Self::MlBasic,
            Encoding::MlLiteralString => Self::MlLiteral,
        }
    }
}

/// Decode a `toml_parser::decoder::Encoding` wire value into `StringForm`.
pub(super) fn read_encoding(encoding: Encoding) -> StringForm {
    StringForm::from(EncodingSchema(encoding))
}

/// Wire schema wrapper converting `toml_parser::decoder::IntegerRadix` into `IntegerRadixKind`.
#[derive(Clone, Copy, Debug)]
struct RadixSchema(IntegerRadix);

impl From<RadixSchema> for IntegerRadixKind {
    fn from(schema: RadixSchema) -> Self {
        match schema.0 {
            IntegerRadix::Dec => Self::Dec,
            IntegerRadix::Hex => Self::Hex,
            IntegerRadix::Oct => Self::Oct,
            IntegerRadix::Bin => Self::Bin,
        }
    }
}

/// Decode a `toml_parser::decoder::IntegerRadix` wire value into `IntegerRadixKind`.
pub(super) fn read_radix(radix: IntegerRadix) -> IntegerRadixKind {
    IntegerRadixKind::from(RadixSchema(radix))
}

/// Build a `toml_parser::Raw` handle from a raw slice and closed `StringForm`.
pub(super) fn raw_from_form(raw: &str, form: StringForm, span: Span) -> Raw<'_> {
    let encoding = match form {
        StringForm::Bare => None,
        StringForm::Basic => Some(Encoding::BasicString),
        StringForm::Literal => Some(Encoding::LiteralString),
        StringForm::MlBasic => Some(Encoding::MlBasicString),
        StringForm::MlLiteral => Some(Encoding::MlLiteralString),
    };
    Raw::new_unchecked(raw, encoding, span)
}

/// Map a string encoding to its lexical `Token` kind.
pub(super) const fn string_token(form: StringForm) -> Token {
    match form {
        StringForm::Bare => Token::BareKey,
        StringForm::Basic => Token::BasicString,
        StringForm::Literal => Token::LiteralString,
        StringForm::MlBasic => Token::MlBasicString,
        StringForm::MlLiteral => Token::MlLiteralString,
    }
}

/// Reset and shrink reusable worker-local buffers to bounded capacities.
pub(super) fn reset_storage(storage: &mut TomlTreeStorage) {
    storage.arena.nodes.clear();
    storage.arena.nodes.shrink_to(ARENA_RETAIN_NODES);
    storage.arena.decoded_text.clear();
    storage
        .arena
        .decoded_text
        .shrink_to(ARENA_RETAIN_TEXT_BYTES);
    storage.errors.clear();
    storage.errors.shrink_to(64_usize);
    storage.decode_buf.clear();
    storage.decode_buf.shrink_to(1_024_usize);
    storage.open_stack.clear();
    storage.open_stack.shrink_to(64_usize);
}

/// Retrieve decoded UTF-8 text from `arena.decoded_text` for `slice`.
#[inline]
pub(super) fn decoded_str(arena: &TomlTreeArena, slice: TextSlice) -> &str {
    let start = usize::try_from(slice.start).unwrap_or(0_usize);
    let len = usize::try_from(slice.len).unwrap_or(0_usize);
    let end = start.saturating_add(len);
    let mut text = "";
    if let Some(sub) = arena.decoded_text.get(start..end) {
        text = sub;
    }
    text
}

/// Retrieve raw UTF-8 text from `source` for an arena `span` shifted by `bom`.
#[inline]
pub(super) fn raw_source_slice(source: SourceText<'_>, span: ByteSpan, bom: Offset) -> &str {
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let start = usize::try_from(u32::from(span.start))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let end = usize::try_from(u32::from(span.end))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let mut text = "";
    if let Some(sub) = source.0.get(start..end) {
        text = sub;
    }
    text
}

/// Format one decoded key segment canonically: bare when safe, quoted when it contains `.` or special chars.
pub(super) fn push_canonical_segment(segment: &str, out: &mut String) {
    let mut is_safe_bare = !segment.is_empty();
    for &byte in segment.as_bytes() {
        if !(byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-') {
            is_safe_bare = false;
            break;
        }
    }
    if is_safe_bare {
        out.push_str(segment);
        return;
    }
    out.push('"');
    for ch in segment.chars() {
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

/// Format a `Key` node's segments into a canonical dotted key string.
pub(super) fn format_key(arena: &TomlTreeArena, key_id: TomlNodeId, out: &mut String) {
    let Some(key_node) = arena
        .nodes
        .get(usize::try_from(key_id.0).unwrap_or(0_usize))
    else {
        return;
    };
    let mut cursor = key_node.first_child;
    let mut first = true;
    while let NodeLink::Node(seg_id) = cursor {
        let Some(seg) = arena
            .nodes
            .get(usize::try_from(seg_id.0).unwrap_or(0_usize))
        else {
            break;
        };
        if !first {
            out.push('.');
        }
        first = false;
        if let NodeDetail::String { decoded, .. } = seg.detail {
            let text = decoded_str(arena, decoded);
            push_canonical_segment(text, out);
        }
        cursor = seg.next_sibling;
    }
}
