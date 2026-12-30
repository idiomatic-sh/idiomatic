//! Pure span conversion, flat-node mapping, and bounded storage management for `ts_yaml`.

use super::constants::{COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP};
use super::types::{
    CanonicalScratch, ChildHit, ExprKeyScratch, FlagBits, OptionalIdx, PointerScratch, SourceText,
    SpanError, TsYamlStorage, YamlBytes, YamlNode, YamlSlice, YamlTextBuffer,
};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, OperatorTag, SiblingEdges,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::{FlatNode, LeafClass, NodeIndex, SiblingPosition};
use ryo_parser_yaml::{
    YamlField, YamlNodeFlagEntry, YamlNodeFlagState, YamlNodeFlags, YamlNodeKind, YamlStorage,
};

/// Wire schema wrapper converting `YamlNodeKind` into domain `Node`.
struct NodeKindSchema(YamlNodeKind);

impl From<NodeKindSchema> for Node {
    fn from(schema: NodeKindSchema) -> Self {
        match schema.0 {
            YamlNodeKind::Stream => Self::Stream,
            YamlNodeKind::Document => Self::Document,
            YamlNodeKind::BlockValue => Self::BlockValue,
            YamlNodeKind::FlowValue => Self::FlowValue,
            YamlNodeKind::BlockMapping => Self::BlockMapping,
            YamlNodeKind::BlockMappingPair => Self::BlockMappingPair,
            YamlNodeKind::BlockSequence => Self::BlockSequence,
            YamlNodeKind::BlockSequenceItem => Self::BlockSequenceItem,
            YamlNodeKind::BlockScalar => Self::BlockScalar,
            YamlNodeKind::FlowMapping => Self::FlowMapping,
            YamlNodeKind::FlowPair => Self::FlowPair,
            YamlNodeKind::FlowSequence => Self::FlowSequence,
            YamlNodeKind::PlainScalar => Self::PlainScalar,
            YamlNodeKind::SingleQuoteScalar => Self::SingleQuoteScalar,
            YamlNodeKind::DoubleQuoteScalar => Self::DoubleQuoteScalar,
            YamlNodeKind::BooleanScalar => Self::BooleanScalar,
            YamlNodeKind::FloatScalar => Self::FloatScalar,
            YamlNodeKind::IntegerScalar => Self::IntegerScalar,
            YamlNodeKind::NullScalar => Self::NullScalar,
            YamlNodeKind::StringScalar => Self::StringScalar,
            YamlNodeKind::EscapeSequence => Self::EscapeSequence,
            YamlNodeKind::Alias => Self::Alias,
            YamlNodeKind::AliasName => Self::AliasName,
            YamlNodeKind::Anchor => Self::Anchor,
            YamlNodeKind::AnchorName => Self::AnchorName,
            YamlNodeKind::Tag => Self::Tag,
            YamlNodeKind::YamlDirective => Self::YamlDirective,
            YamlNodeKind::YamlVersion => Self::YamlVersion,
            YamlNodeKind::TagDirective => Self::TagDirective,
            YamlNodeKind::TagHandle => Self::TagHandle,
            YamlNodeKind::TagPrefix => Self::TagPrefix,
            YamlNodeKind::ReservedDirective => Self::ReservedDirective,
            YamlNodeKind::DirectiveName => Self::DirectiveName,
            YamlNodeKind::DirectiveParameter => Self::DirectiveParameter,
        }
    }
}

/// Wire schema wrapper converting `YamlField` into vocabulary `FieldCode`.
struct FieldSchema(YamlField);

impl From<FieldSchema> for FieldCode {
    fn from(schema: FieldSchema) -> Self {
        match schema.0 {
            YamlField::None => Self::NO_FIELD,
            YamlField::Key => Field::Key.into(),
            YamlField::Value => Field::Value.into(),
        }
    }
}

/// Wire schema wrapper converting `ryo_parser::SiblingPosition` into `SiblingEdges`.
struct SiblingSchema(SiblingPosition);

impl From<SiblingSchema> for SiblingEdges {
    fn from(schema: SiblingSchema) -> Self {
        match schema.0 {
            SiblingPosition::Only => Self::Neither,
            SiblingPosition::First => Self::NoPrev,
            SiblingPosition::Middle => Self::Both,
            SiblingPosition::Last => Self::NoNext,
        }
    }
}

/// Construct empty worker-local parser, comments, and diagnostics scratch storage for `ts_yaml`.
pub(super) const fn new_storage() -> TsYamlStorage {
    TsYamlStorage {
        parser: YamlStorage::empty(),
        comments: Vec::new(),
        diagnostics: Vec::new(),
    }
}

/// Construct an empty reusable `ExprKeyScratch` with zero upfront heap allocations.
pub(super) const fn empty_expr_key_scratch() -> ExprKeyScratch {
    ExprKeyScratch {
        canonical: CanonicalScratch {
            out: YamlTextBuffer(String::new()),
            entries: Vec::new(),
            reorder_buf: YamlTextBuffer(String::new()),
        },
        stack: Vec::new(),
        active_key_start: Vec::new(),
    }
}

/// Construct an empty reusable `PointerScratch` with zero upfront heap allocations.
pub(super) const fn empty_pointer_scratch() -> PointerScratch {
    PointerScratch {
        segments: Vec::new(),
        output: YamlTextBuffer(String::new()),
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
pub(super) fn sibling_position_to_edges(position: SiblingPosition) -> SiblingEdges {
    SiblingEdges::from(SiblingSchema(position))
}

/// Convert compact `YamlNodeKind` to domain `Node`.
#[inline]
pub(super) fn flat_to_node(kind: YamlNodeKind) -> Node {
    Node::from(NodeKindSchema(kind))
}

/// Convert compact `YamlNodeKind` directly to vocabulary `KindBits`.
#[inline]
pub(super) fn flat_kind_bits(kind: YamlNodeKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(flat_to_node(kind)))
}

/// Convert compact `YamlField` to vocabulary `FieldCode`.
#[inline]
pub(super) fn flat_field_code(field: YamlField) -> FieldCode {
    FieldCode::from(FieldSchema(field))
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
pub(super) fn flat_node_span(flat: FlatNode<YamlNodeKind, YamlField>) -> ByteSpan {
    ByteSpan {
        start: Offset::from(u32::from(flat.start())),
        end: Offset::from(u32::from(flat.end())),
    }
}

/// Build `NodeFacts` for an already-fetched flat YAML AST node.
#[inline]
pub(super) fn flat_node_facts(flat: FlatNode<YamlNodeKind, YamlField>) -> NodeFacts {
    NodeFacts {
        kind: flat_kind_bits(flat.kind()),
        field: flat_field_code(flat.field()),
        tag: OperatorTag::Absent,
        span: flat_node_span(flat),
    }
}

/// Look up a validated flat node by `YamlNode`, failing loudly if corrupted/out-of-bounds.
#[inline]
pub(super) fn require_node(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node: YamlNode,
) -> FlatNode<YamlNodeKind, YamlField> {
    require_node_at(nodes, u32_to_usize(node.0))
}

/// Look up a validated flat node by `usize` index, failing loudly if out-of-bounds.
#[inline]
pub(super) fn require_node_at(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    idx: usize,
) -> FlatNode<YamlNodeKind, YamlField> {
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

/// O(1) check whether `node` carries any non-`Plain` auxiliary flag bit.
#[inline]
pub(super) fn node_has_flag(bits: FlagBits<'_>, node: YamlNode) -> Flag {
    let Ok(idx) = NodeIndex::try_from(node.0) else {
        return Flag::Lowered;
    };
    match ryo_parser_yaml::has_node_flag(bits.0, idx) {
        YamlNodeFlagState::Flagged => Flag::Raised,
        YamlNodeFlagState::Plain => Flag::Lowered,
    }
}

/// Look up auxiliary `YamlNodeFlags` for `node` in the sparse sorted side-table (`Plain` when omitted).
#[inline]
pub(super) fn node_flags_at(flags: &[YamlNodeFlagEntry], node: YamlNode) -> YamlNodeFlags {
    if flags.is_empty() {
        return YamlNodeFlags::Plain;
    }
    match flags.binary_search_by_key(&node.0, |entry| u32::from(entry.node_index)) {
        Ok(pos) => match flags.get(pos) {
            Some(entry) => entry.flags,
            None => YamlNodeFlags::Plain,
        },
        Err(_) => YamlNodeFlags::Plain,
    }
}

/// Half-open UTF-8 byte span of validated `node` in original file coordinates.
#[inline]
pub(super) fn node_span(nodes: &[FlatNode<YamlNodeKind, YamlField>], node: YamlNode) -> ByteSpan {
    flat_node_span(require_node(nodes, node))
}

/// Borrow the validated UTF-8 source slice spanned by `flat`, returning `Err(SpanError::OutOfBounds)` if invalid.
#[inline]
pub(super) fn flat_text<'a>(
    flat: FlatNode<YamlNodeKind, YamlField>,
    source: SourceText<'a>,
) -> Result<YamlSlice<'a>, SpanError> {
    let start = u32_to_usize(u32::from(flat.start()));
    let end = u32_to_usize(u32::from(flat.end()));
    match source.0.get(start..end) {
        Some(slice) => Ok(YamlSlice(slice)),
        None => Err(SpanError::OutOfBounds),
    }
}

/// Borrow the raw UTF-8 byte slice spanned by `flat` without re-checking UTF-8 char boundaries.
#[inline]
pub(super) fn flat_bytes<'a>(
    flat: FlatNode<YamlNodeKind, YamlField>,
    source: SourceText<'a>,
) -> Result<YamlBytes<'a>, SpanError> {
    let start = u32_to_usize(u32::from(flat.start()));
    let end = u32_to_usize(u32::from(flat.end()));
    match source.0.as_bytes().get(start..end) {
        Some(slice) => Ok(YamlBytes(slice)),
        None => Err(SpanError::OutOfBounds),
    }
}

/// Look up the direct child of `pair` carrying `target_field` (`YamlField::Key` or `YamlField::Value`).
#[inline]
pub(super) fn pair_field_child(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    pair: YamlNode,
    target_field: YamlField,
) -> FieldChild<YamlNode> {
    let Some(&pair_flat) = nodes.get(u32_to_usize(pair.0)) else {
        return FieldChild::Absent;
    };
    if !matches!(
        pair_flat.kind(),
        YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair
    ) {
        return FieldChild::Absent;
    }
    let Some(first_idx) = pair.0.checked_add(1_u32) else {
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

/// Look up the first direct child of `node` that is neither `Anchor` nor `Tag`.
#[inline]
pub(super) fn first_value_child(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node: YamlNode,
) -> ChildHit {
    let Some(&flat) = nodes.get(u32_to_usize(node.0)) else {
        return ChildHit::Absent;
    };
    let Some(mut child) = node.0.checked_add(1_u32) else {
        return ChildHit::Absent;
    };
    let end = u32::from(flat.subtree_end());
    while child < end {
        let Some(&child_flat) = nodes.get(u32_to_usize(child)) else {
            break;
        };
        if !matches!(child_flat.kind(), YamlNodeKind::Anchor | YamlNodeKind::Tag) {
            return ChildHit::Found {
                node: YamlNode(child),
                kind: child_flat.kind(),
            };
        }
        child = u32::from(child_flat.subtree_end());
    }
    ChildHit::Absent
}

/// Look up the optional direct `YamlNodeKind::Tag` child of a `BlockValue`/`FlowValue` wrapper.
#[inline]
pub(super) fn wrapper_tag_child(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    wrap: YamlNode,
) -> OptionalIdx {
    let Some(&flat) = nodes.get(u32_to_usize(wrap.0)) else {
        return OptionalIdx::Absent;
    };
    let Some(mut child) = wrap.0.checked_add(1_u32) else {
        return OptionalIdx::Absent;
    };
    let end = u32::from(flat.subtree_end());
    while child < end {
        let Some(&child_flat) = nodes.get(u32_to_usize(child)) else {
            break;
        };
        if child_flat.kind() == YamlNodeKind::Tag {
            return OptionalIdx::At(YamlNode(child));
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
