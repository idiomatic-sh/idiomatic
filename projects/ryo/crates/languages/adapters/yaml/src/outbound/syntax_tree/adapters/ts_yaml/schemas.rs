//! Pure span conversion, flat-node mapping, and bounded storage management for `ts_yaml`.

use super::constants::{COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP};
use super::types::{
    ChildHit, FlatYamlNode, OptionalIdx, SourceText, SpanError, TsYamlStorage, YamlNode,
};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, SiblingEdges};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::{LeafClass, ParserStorageServicePort as _, SiblingPosition};
use ryo_parser_yaml::{YamlField, YamlNodeFlagEntry, YamlNodeFlags, YamlNodeKind, YamlStorage};

/// Construct empty worker-local parser, comments, and diagnostics scratch storage for `ts_yaml`.
pub(super) const fn new_storage() -> TsYamlStorage {
    TsYamlStorage {
        parser: YamlStorage::empty(),
        comments: Vec::new(),
        diagnostics: Vec::new(),
    }
}

/// Clear and cap all reusable worker storage buffers after completing or rejecting a file.
pub(super) fn reset_storage(storage: &mut TsYamlStorage) {
    storage.parser.reset_storage();
    storage.comments.clear();
    if storage.comments.capacity() > COMMENTS_RETAIN_CAP {
        storage.comments.shrink_to(COMMENTS_RETAIN_CAP);
    }
    storage.diagnostics.clear();
    if storage.diagnostics.capacity() > DIAGNOSTICS_RETAIN_CAP {
        storage.diagnostics.shrink_to(DIAGNOSTICS_RETAIN_CAP);
    }
}

/// Downgrade a populated worker-local comments buffer to an immutable `'ast` slice.
#[inline]
pub(super) fn freeze_comments(buf: &mut Vec<RawComment>) -> &[RawComment] {
    buf.as_slice()
}

/// Validate that the complete original source length fits within `Offset`.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    match u32::try_from(total_bytes) {
        Ok(len) => Ok(Offset::from(len)),
        Err(_) => Err(WalkError::Library),
    }
}

/// Checked conversion from `usize` index or byte offset into `u32`, failing loudly on overflow.
#[inline]
pub(super) fn checked_u32(value: usize) -> Result<u32, WalkError> {
    match u32::try_from(value) {
        Ok(narrow) => Ok(narrow),
        Err(_) => Err(WalkError::Library),
    }
}

/// Convert a `u32` node index or byte offset into `usize` (fails loudly if platform `usize < u32`).
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "YAML u32 index {value} does not fit in usize"
    );
    std::process::abort()
}

/// Convert `ryo_parser::SiblingPosition` directly into `ryo_language` `SiblingEdges`.
#[inline]
pub(super) const fn sibling_position_to_edges(position: SiblingPosition) -> SiblingEdges {
    match position {
        SiblingPosition::Only => SiblingEdges::Neither,
        SiblingPosition::First => SiblingEdges::NoPrev,
        SiblingPosition::Middle => SiblingEdges::Both,
        SiblingPosition::Last => SiblingEdges::NoNext,
    }
}

/// Convert compact `YamlNodeKind` to domain `Node`.
#[inline]
pub(super) const fn flat_to_node(kind: YamlNodeKind) -> Node {
    match kind {
        YamlNodeKind::Stream => Node::Stream,
        YamlNodeKind::Document => Node::Document,
        YamlNodeKind::BlockValue => Node::BlockValue,
        YamlNodeKind::FlowValue => Node::FlowValue,
        YamlNodeKind::BlockMapping => Node::BlockMapping,
        YamlNodeKind::BlockMappingPair => Node::BlockMappingPair,
        YamlNodeKind::BlockSequence => Node::BlockSequence,
        YamlNodeKind::BlockSequenceItem => Node::BlockSequenceItem,
        YamlNodeKind::BlockScalar => Node::BlockScalar,
        YamlNodeKind::FlowMapping => Node::FlowMapping,
        YamlNodeKind::FlowPair => Node::FlowPair,
        YamlNodeKind::FlowSequence => Node::FlowSequence,
        YamlNodeKind::PlainScalar => Node::PlainScalar,
        YamlNodeKind::SingleQuoteScalar => Node::SingleQuoteScalar,
        YamlNodeKind::DoubleQuoteScalar => Node::DoubleQuoteScalar,
        YamlNodeKind::BooleanScalar => Node::BooleanScalar,
        YamlNodeKind::FloatScalar => Node::FloatScalar,
        YamlNodeKind::IntegerScalar => Node::IntegerScalar,
        YamlNodeKind::NullScalar => Node::NullScalar,
        YamlNodeKind::StringScalar => Node::StringScalar,
        YamlNodeKind::EscapeSequence => Node::EscapeSequence,
        YamlNodeKind::Alias => Node::Alias,
        YamlNodeKind::AliasName => Node::AliasName,
        YamlNodeKind::Anchor => Node::Anchor,
        YamlNodeKind::AnchorName => Node::AnchorName,
        YamlNodeKind::Tag => Node::Tag,
        YamlNodeKind::YamlDirective => Node::YamlDirective,
        YamlNodeKind::YamlVersion => Node::YamlVersion,
        YamlNodeKind::TagDirective => Node::TagDirective,
        YamlNodeKind::TagHandle => Node::TagHandle,
        YamlNodeKind::TagPrefix => Node::TagPrefix,
        YamlNodeKind::ReservedDirective => Node::ReservedDirective,
        YamlNodeKind::DirectiveName => Node::DirectiveName,
        YamlNodeKind::DirectiveParameter => Node::DirectiveParameter,
    }
}

/// Convert compact `YamlNodeKind` directly to vocabulary `KindBits`.
#[inline]
pub(super) fn flat_kind_bits(kind: YamlNodeKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(flat_to_node(kind)))
}

/// Convert compact `YamlField` to vocabulary `FieldCode`.
#[inline]
pub(super) fn flat_field_code(field: YamlField) -> FieldCode {
    match field {
        YamlField::None => FieldCode::NO_FIELD,
        YamlField::Key => FieldCode::from(Field::Key),
        YamlField::Value => FieldCode::from(Field::Value),
    }
}

/// Whether `kind` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn flat_is_leaf(kind: YamlNodeKind) -> Flag {
    match kind.leaf_class() {
        LeafClass::Leaf => Flag::Raised,
        LeafClass::Branch => Flag::Lowered,
    }
}

/// Half-open UTF-8 byte span of `flat` in original file coordinates.
#[inline]
pub(super) fn flat_node_span(flat: FlatYamlNode) -> ByteSpan {
    ByteSpan {
        start: Offset::from(u32::from(flat.start())),
        end: Offset::from(u32::from(flat.end())),
    }
}

/// Look up a validated `FlatYamlNode` by `YamlNode`, failing loudly if corrupted/out-of-bounds.
#[inline]
pub(super) fn require_node(nodes: &[FlatYamlNode], node: YamlNode) -> FlatYamlNode {
    let idx = u32_to_usize(node.0);
    if let Some(&flat) = nodes.get(idx) {
        return flat;
    }
    assert!(
        idx < nodes.len(),
        "invalid YamlNode({idx}) outside validated arena length {}",
        nodes.len()
    );
    std::process::abort()
}

/// O(1) check whether `node_idx` carries any non-`Plain` auxiliary flag bit.
#[inline]
pub(super) fn node_has_flag(bits: &[u64], node_idx: u32) -> Flag {
    let idx = u32_to_usize(node_idx);
    match bits.get(idx >> 6_u32) {
        Some(&word) if (word & (1_u64 << (idx & 63_usize))) != 0_u64 => Flag::Raised,
        Some(_) | None => Flag::Lowered,
    }
}

/// Look up auxiliary `YamlNodeFlags` for `node_idx` in the sparse sorted side-table (`Plain` when omitted).
#[inline]
pub(super) fn node_flags_at(flags: &[YamlNodeFlagEntry], node_idx: u32) -> YamlNodeFlags {
    if flags.is_empty() {
        return YamlNodeFlags::Plain;
    }
    match flags.binary_search_by_key(&node_idx, |entry| u32::from(entry.node_index)) {
        Ok(pos) => match flags.get(pos) {
            Some(entry) => entry.flags,
            None => YamlNodeFlags::Plain,
        },
        Err(_) => YamlNodeFlags::Plain,
    }
}

/// Half-open UTF-8 byte span of validated `node` in original file coordinates.
#[inline]
pub(super) fn node_span(nodes: &[FlatYamlNode], node: YamlNode) -> ByteSpan {
    flat_node_span(require_node(nodes, node))
}

/// Borrow the validated UTF-8 source slice spanned by `flat`, returning `Err(SpanError)` if invalid.
#[inline]
pub(super) fn flat_text(flat: FlatYamlNode, source: SourceText<'_>) -> Result<&str, SpanError> {
    let start = u32_to_usize(u32::from(flat.start()));
    let end = u32_to_usize(u32::from(flat.end()));
    match source.0.get(start..end) {
        Some(slice) => Ok(slice),
        None => Err(SpanError),
    }
}

/// Borrow the raw UTF-8 byte slice spanned by `flat` without re-checking UTF-8 char boundaries.
#[inline]
pub(super) fn flat_bytes(flat: FlatYamlNode, source: SourceText<'_>) -> Result<&[u8], SpanError> {
    let start = u32_to_usize(u32::from(flat.start()));
    let end = u32_to_usize(u32::from(flat.end()));
    match source.0.as_bytes().get(start..end) {
        Some(slice) => Ok(slice),
        None => Err(SpanError),
    }
}

/// Look up the direct child of `pair_idx` carrying `target_field` (`YamlField::Key` or `YamlField::Value`).
#[inline]
pub(super) fn pair_field_child(
    nodes: &[FlatYamlNode],
    pair_idx: u32,
    target_field: YamlField,
) -> FieldChild<YamlNode> {
    let Some(&pair_flat) = nodes.get(u32_to_usize(pair_idx)) else {
        return FieldChild::Absent;
    };
    if !matches!(
        pair_flat.kind(),
        YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair
    ) {
        return FieldChild::Absent;
    }
    let Some(first_idx) = pair_idx.checked_add(1_u32) else {
        return FieldChild::Absent;
    };
    let pair_end = u32::from(pair_flat.subtree_end());
    if first_idx >= pair_end {
        return FieldChild::Absent;
    }
    let Some(&first_flat) = nodes.get(u32_to_usize(first_idx)) else {
        return FieldChild::Absent;
    };
    if first_flat.field() == target_field {
        return FieldChild::Single(YamlNode(first_idx));
    }
    let second_idx = u32::from(first_flat.subtree_end());
    if second_idx < pair_end
        && let Some(&second_flat) = nodes.get(u32_to_usize(second_idx))
        && second_flat.field() == target_field
    {
        return FieldChild::Single(YamlNode(second_idx));
    }
    FieldChild::Absent
}

/// Look up the first direct child of `node_idx` that is neither `Anchor` nor `Tag`.
#[inline]
pub(super) fn first_value_child(nodes: &[FlatYamlNode], node_idx: u32) -> ChildHit {
    let Some(&flat) = nodes.get(u32_to_usize(node_idx)) else {
        return ChildHit::Absent;
    };
    let Some(mut child) = node_idx.checked_add(1_u32) else {
        return ChildHit::Absent;
    };
    let end = u32::from(flat.subtree_end());
    while child < end {
        let Some(&child_flat) = nodes.get(u32_to_usize(child)) else {
            break;
        };
        if !matches!(child_flat.kind(), YamlNodeKind::Anchor | YamlNodeKind::Tag) {
            return ChildHit::Found(child, child_flat.kind());
        }
        child = u32::from(child_flat.subtree_end());
    }
    ChildHit::Absent
}

/// Look up the optional direct `YamlNodeKind::Tag` child of a `BlockValue`/`FlowValue` wrapper.
#[inline]
pub(super) fn wrapper_tag_child(nodes: &[FlatYamlNode], wrap_idx: u32) -> OptionalIdx {
    let Some(&flat) = nodes.get(u32_to_usize(wrap_idx)) else {
        return OptionalIdx::Absent;
    };
    let Some(mut child) = wrap_idx.checked_add(1_u32) else {
        return OptionalIdx::Absent;
    };
    let end = u32::from(flat.subtree_end());
    while child < end {
        let Some(&child_flat) = nodes.get(u32_to_usize(child)) else {
            break;
        };
        if child_flat.kind() == YamlNodeKind::Tag {
            return OptionalIdx::At(child);
        }
        if child_flat.kind() != YamlNodeKind::Anchor {
            break;
        }
        child = u32::from(child_flat.subtree_end());
    }
    OptionalIdx::Absent
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
