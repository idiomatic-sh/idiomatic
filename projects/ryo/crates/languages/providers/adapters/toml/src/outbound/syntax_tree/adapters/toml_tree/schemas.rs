//! Pure TOML span conversion, classification, storage reset, and canonical key helpers.

use super::constants::{
    ARENA_RETAIN_NODES, ARENA_RETAIN_TEXT_BYTES, EMPTY_TEXT, ESC_BACKSLASH, ESC_CR, ESC_NEWLINE,
    ESC_QUOTE, ESC_TAB,
};
use super::types::{
    AstNode, AstNodeLookup, IntegerRadixKind, NodeDetail, NodeLink, SourceText, StringForm,
    TextSlice, TomlNodeId, TomlText, TomlTextBuf, TomlTreeArena, TomlTreeStorage,
};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, Flag, Offset};
use toml_parser::decoder::{Encoding, IntegerRadix};
use toml_parser::{Raw, Span};

/// Convert a validated `u32` node index or byte offset into `usize` without lossy fallbacks.
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "TOML u32 index {value} does not fit in usize"
    );
    std::process::abort()
}

/// Convert a validated `usize` byte offset or node count into `u32` without lossy fallbacks.
#[inline]
pub(super) fn usize_to_u32(value: usize) -> u32 {
    if let Ok(narrow) = u32::try_from(value) {
        return narrow;
    }
    assert!(
        u32::try_from(value).is_ok(),
        "TOML usize index {value} exceeds u32::MAX"
    );
    std::process::abort()
}

/// Convert a `usize` byte offset into an `Offset` shifted by `bom`.
#[inline]
pub(super) fn to_offset(byte_pos: usize, bom: Offset) -> Offset {
    let local = usize_to_u32(byte_pos);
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

/// Look up an arena node by `TomlNodeId`.
#[inline]
pub(super) fn node_at(arena: &TomlTreeArena, id: TomlNodeId) -> AstNodeLookup<'_> {
    match arena.nodes.get(u32_to_usize(id.0)) {
        Some(node) => AstNodeLookup::Found(node),
        None => AstNodeLookup::Absent,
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
pub(super) fn raw_from_form<'a>(raw: TomlText<'a>, form: StringForm, span: Span) -> Raw<'a> {
    let encoding = match form {
        StringForm::Bare => None,
        StringForm::Basic => Some(Encoding::BasicString),
        StringForm::Literal => Some(Encoding::LiteralString),
        StringForm::MlBasic => Some(Encoding::MlBasicString),
        StringForm::MlLiteral => Some(Encoding::MlLiteralString),
    };
    Raw::new_unchecked(raw.0, encoding, span)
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
    storage.arena.decoded_text.0.clear();
    storage
        .arena
        .decoded_text
        .0
        .shrink_to(ARENA_RETAIN_TEXT_BYTES);
    storage.errors.clear();
    storage.errors.shrink_to(64_usize);
    storage.decode_buf.0.clear();
    storage.decode_buf.0.shrink_to(1_024_usize);
    storage.open_stack.clear();
    storage.open_stack.shrink_to(64_usize);
}

/// Retrieve decoded UTF-8 text from `arena.decoded_text` for `slice`.
#[inline]
pub(super) fn decoded_str(arena: &TomlTreeArena, slice: TextSlice) -> TomlText<'_> {
    let start = u32_to_usize(u32::from(slice.start));
    let len = u32_to_usize(slice.len.0);
    let end = start.saturating_add(len);
    if let Some(sub) = arena.decoded_text.0.get(start..end) {
        TomlText(sub)
    } else {
        TomlText(EMPTY_TEXT)
    }
}

/// Retrieve raw UTF-8 text from `source` for an arena `span` shifted by `bom`.
#[inline]
pub(super) fn raw_source_slice<'a>(
    source: SourceText<'a>,
    span: ByteSpan,
    bom: Offset,
) -> TomlText<'a> {
    let shift = u32_to_usize(u32::from(bom));
    let start = u32_to_usize(u32::from(span.start)).saturating_sub(shift);
    let end = u32_to_usize(u32::from(span.end)).saturating_sub(shift);
    if let Some(sub) = source.0.get(start..end) {
        TomlText(sub)
    } else {
        TomlText(EMPTY_TEXT)
    }
}

/// Format one decoded key segment canonically: bare when safe, quoted when it contains `.` or special chars.
pub(super) fn push_canonical_segment(segment: TomlText<'_>, out: &mut TomlTextBuf) {
    let mut is_safe_bare = !segment.0.is_empty();
    for &byte in segment.0.as_bytes() {
        if !(byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-') {
            is_safe_bare = false;
            break;
        }
    }
    if is_safe_bare {
        out.0.push_str(segment.0);
        return;
    }
    out.0.push('"');
    for ch in segment.0.chars() {
        match ch {
            '"' => out.0.push_str(ESC_QUOTE),
            '\\' => out.0.push_str(ESC_BACKSLASH),
            '\n' => out.0.push_str(ESC_NEWLINE),
            '\r' => out.0.push_str(ESC_CR),
            '\t' => out.0.push_str(ESC_TAB),
            other => out.0.push(other),
        }
    }
    out.0.push('"');
}

/// Format a `Key` node's segments into a canonical dotted key string.
pub(super) fn format_key(arena: &TomlTreeArena, key_id: TomlNodeId, out: &mut TomlTextBuf) {
    let AstNodeLookup::Found(key_node) = node_at(arena, key_id) else {
        return;
    };
    let mut cursor = key_node.first_child;
    let mut first = true;
    while let NodeLink::Node(seg_id) = cursor {
        let AstNodeLookup::Found(seg) = node_at(arena, seg_id) else {
            break;
        };
        if !first {
            out.0.push('.');
        }
        first = false;
        if let NodeDetail::String { decoded, .. } = seg.detail {
            let text = decoded_str(arena, decoded);
            push_canonical_segment(text, out);
        }
        cursor = seg.next_sibling;
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
