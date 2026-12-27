//! Pure span conversion, flat-node mapping, and bounded storage management for `ts_yaml`.

use super::constants::{
    ALLOCATOR_RETAIN_BYTES, COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP, RETAIN_BLOCK_SCALAR_CAP,
    RETAIN_NODE_CAP,
};
use super::types::{
    AllocatorSlot, ChildHit, FlatField, FlatKind, FlatTreeBuffers, FlatYamlNode, SourceText,
    TsYamlStorage, YamlNode,
};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use oxc_yaml_parser::Allocator;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Construct empty worker-local parser arena and flat-node scratch storage for `ts_yaml`.
pub(super) const fn new_storage() -> TsYamlStorage {
    TsYamlStorage {
        allocator: AllocatorSlot::Uninitialized,
        flat: FlatTreeBuffers {
            nodes: Vec::new(),
            block_scalars: Vec::new(),
            comment_spans: Vec::new(),
        },
        comments: Vec::new(),
        diagnostics: Vec::new(),
    }
}

/// Obtain or lazily initialize the reusable `oxc_yaml_parser::Allocator` inside `slot`.
pub(super) fn ensure_allocator(slot: &mut AllocatorSlot) -> Result<&mut Allocator, WalkError> {
    if matches!(slot, AllocatorSlot::Uninitialized) {
        *slot = AllocatorSlot::Ready(Allocator::new());
    }
    match slot {
        AllocatorSlot::Ready(allocator) => Ok(allocator),
        AllocatorSlot::Uninitialized => Err(WalkError::Library),
    }
}

/// Reset or release the bump arena immediately after flat lowering finishes.
pub(super) fn reset_allocator(slot: &mut AllocatorSlot) {
    let should_drop = match &*slot {
        AllocatorSlot::Ready(allocator) => allocator.capacity() > ALLOCATOR_RETAIN_BYTES,
        AllocatorSlot::Uninitialized => false,
    };
    if should_drop {
        *slot = AllocatorSlot::Uninitialized;
    } else if let AllocatorSlot::Ready(allocator) = slot {
        allocator.reset();
    } else {
        // Allocator was not initialized.
    }
}

/// Clear and cap all reusable worker storage buffers after completing or rejecting a file.
pub(super) fn reset_storage(storage: &mut TsYamlStorage) {
    reset_allocator(&mut storage.allocator);
    storage.flat.nodes.clear();
    if storage.flat.nodes.capacity() > RETAIN_NODE_CAP {
        storage.flat.nodes.shrink_to(RETAIN_NODE_CAP);
    }
    storage.flat.block_scalars.clear();
    if storage.flat.block_scalars.capacity() > RETAIN_BLOCK_SCALAR_CAP {
        storage
            .flat
            .block_scalars
            .shrink_to(RETAIN_BLOCK_SCALAR_CAP);
    }
    storage.flat.comment_spans.clear();
    if storage.flat.comment_spans.capacity() > COMMENTS_RETAIN_CAP {
        storage.flat.comment_spans.shrink_to(COMMENTS_RETAIN_CAP);
    }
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

/// Checked coordinate conversion failure when a byte offset plus BOM exceeds `u32::MAX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OffsetOverflow;

/// Validate that the complete original source length (including BOM) fits within `Offset`.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    match u32::try_from(total_bytes) {
        Ok(len) => Ok(Offset::from(len)),
        Err(_) => Err(WalkError::Library),
    }
}

/// Convert a post-BOM `usize` byte offset into a checked BOM-shifted `Offset`.
#[inline]
pub(super) fn checked_offset(byte_pos: usize, bom: Offset) -> Result<Offset, OffsetOverflow> {
    let Ok(local) = u32::try_from(byte_pos) else {
        return Err(OffsetOverflow);
    };
    match u32::from(bom).checked_add(local) {
        Some(total) => Ok(Offset::from(total)),
        None => Err(OffsetOverflow),
    }
}

/// Convert a post-BOM `usize` byte offset into a BOM-shifted `Offset` after `validate_source_len`.
#[inline]
pub(super) fn to_offset(byte_pos: usize, bom: Offset) -> Offset {
    if let Ok(offset) = checked_offset(byte_pos, bom) {
        offset
    } else {
        let max_local = usize::try_from(u32::MAX - u32::from(bom)).unwrap_or(0_usize);
        assert!(
            byte_pos <= max_local,
            "YAML offset {byte_pos} plus BOM {} exceeded u32::MAX despite open_tree length check",
            u32::from(bom)
        );
        Offset::from(0_u32)
    }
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

/// Convert a `usize` index or offset into `u32`.
#[inline]
pub(super) fn usize_to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// Raw byte range paired with the file's leading BOM offset.
pub(super) struct TsRangeSpanSchema {
    /// Start byte offset relative to the post-BOM slice.
    pub(super) start: usize,
    /// Exclusive end byte offset relative to the post-BOM slice.
    pub(super) end: usize,
    /// Byte length of the optional leading UTF-8 BOM.
    pub(super) bom: Offset,
}

impl From<TsRangeSpanSchema> for ByteSpan {
    fn from(schema: TsRangeSpanSchema) -> Self {
        Self {
            start: to_offset(schema.start, schema.bom),
            end: to_offset(schema.end, schema.bom),
        }
    }
}

/// Convert compact `FlatKind` to domain `Node`.
#[inline]
pub(super) const fn flat_to_node(kind: FlatKind) -> Node {
    match kind {
        FlatKind::Stream => Node::Stream,
        FlatKind::Document => Node::Document,
        FlatKind::BlockValue => Node::BlockValue,
        FlatKind::FlowValue => Node::FlowValue,
        FlatKind::BlockMapping => Node::BlockMapping,
        FlatKind::BlockMappingPair => Node::BlockMappingPair,
        FlatKind::BlockSequence => Node::BlockSequence,
        FlatKind::BlockSequenceItem => Node::BlockSequenceItem,
        FlatKind::BlockScalar => Node::BlockScalar,
        FlatKind::FlowMapping => Node::FlowMapping,
        FlatKind::FlowPair => Node::FlowPair,
        FlatKind::FlowSequence => Node::FlowSequence,
        FlatKind::PlainScalar => Node::PlainScalar,
        FlatKind::SingleQuoteScalar => Node::SingleQuoteScalar,
        FlatKind::DoubleQuoteScalar => Node::DoubleQuoteScalar,
        FlatKind::BooleanScalar => Node::BooleanScalar,
        FlatKind::FloatScalar => Node::FloatScalar,
        FlatKind::IntegerScalar => Node::IntegerScalar,
        FlatKind::NullScalar => Node::NullScalar,
        FlatKind::StringScalar => Node::StringScalar,
        FlatKind::EscapeSequence => Node::EscapeSequence,
        FlatKind::Alias => Node::Alias,
        FlatKind::AliasName => Node::AliasName,
        FlatKind::Anchor => Node::Anchor,
        FlatKind::AnchorName => Node::AnchorName,
        FlatKind::Tag => Node::Tag,
        FlatKind::YamlDirective => Node::YamlDirective,
        FlatKind::YamlVersion => Node::YamlVersion,
        FlatKind::TagDirective => Node::TagDirective,
        FlatKind::TagHandle => Node::TagHandle,
        FlatKind::TagPrefix => Node::TagPrefix,
        FlatKind::ReservedDirective => Node::ReservedDirective,
        FlatKind::DirectiveName => Node::DirectiveName,
        FlatKind::DirectiveParameter => Node::DirectiveParameter,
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
        FlatField::Key => FieldCode::from(Field::Key),
        FlatField::Value => FieldCode::from(Field::Value),
    }
}

/// Whether `kind` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn flat_is_leaf(kind: FlatKind) -> Flag {
    if matches!(
        kind,
        FlatKind::BlockScalar
            | FlatKind::BooleanScalar
            | FlatKind::FloatScalar
            | FlatKind::IntegerScalar
            | FlatKind::NullScalar
            | FlatKind::StringScalar
            | FlatKind::EscapeSequence
            | FlatKind::AliasName
            | FlatKind::AnchorName
            | FlatKind::Tag
            | FlatKind::YamlVersion
            | FlatKind::TagHandle
            | FlatKind::TagPrefix
            | FlatKind::DirectiveName
            | FlatKind::DirectiveParameter
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Half-open UTF-8 byte span of `flat` in original file coordinates.
#[inline]
pub(super) const fn flat_node_span(
    flat: FlatYamlNode,
    bom: Offset,
    source_len: Offset,
) -> ByteSpan {
    if matches!(flat.kind, FlatKind::Stream) {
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
    nodes: &[FlatYamlNode],
    node: YamlNode,
    bom: Offset,
    source_len: Offset,
) -> ByteSpan {
    match nodes.get(u32_to_usize(node.0)) {
        Some(&flat) => flat_node_span(flat, bom, source_len),
        None => ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(0_u32),
        },
    }
}

/// Borrow the source slice spanned by `flat`.
#[inline]
pub(super) fn flat_text(flat: FlatYamlNode, source: SourceText<'_>) -> &str {
    let start = u32_to_usize(flat.start);
    let end = u32_to_usize(flat.end);
    let Some(slice) = source.0.get(start..end) else {
        return "";
    };
    slice
}

/// Look up the direct child of `pair_idx` carrying `target_field` (`FlatField::Key` or `FlatField::Value`).
#[inline]
pub(super) fn pair_field_child(
    nodes: &[FlatYamlNode],
    pair_idx: u32,
    target_field: FlatField,
) -> FieldChild<YamlNode> {
    let Some(&pair_flat) = nodes.get(u32_to_usize(pair_idx)) else {
        return FieldChild::Absent;
    };
    if !matches!(
        pair_flat.kind,
        FlatKind::BlockMappingPair | FlatKind::FlowPair
    ) {
        return FieldChild::Absent;
    }
    let first_idx = pair_idx.saturating_add(1_u32);
    if first_idx >= pair_flat.subtree_end {
        return FieldChild::Absent;
    }
    let Some(&first_flat) = nodes.get(u32_to_usize(first_idx)) else {
        return FieldChild::Absent;
    };
    if first_flat.field == target_field {
        return FieldChild::Single(YamlNode(first_idx));
    }
    let second_idx = first_flat.subtree_end;
    if second_idx < pair_flat.subtree_end
        && let Some(&second_flat) = nodes.get(u32_to_usize(second_idx))
        && second_flat.field == target_field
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
    let mut child = node_idx.saturating_add(1_u32);
    while child < flat.subtree_end {
        let Some(&child_flat) = nodes.get(u32_to_usize(child)) else {
            break;
        };
        if !matches!(child_flat.kind, FlatKind::Anchor | FlatKind::Tag) {
            return ChildHit::Found(child, child_flat.kind);
        }
        child = child_flat.subtree_end;
    }
    ChildHit::Absent
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
