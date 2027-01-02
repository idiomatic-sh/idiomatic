//! Lazy O(N) parent-linked RFC 6901 JSON Pointer (`QualifiedName`) pass over flat YAML nodes.

use super::super::constants::{
    EMPTY_TEXT, POINTER_ENTRY_EXCLUDED, POINTER_ENTRY_ROOT, POINTER_ENTRY_UNREPRESENTABLE,
    POINTER_MAX_NODE_IDX, POINTER_PARENT_ROOT, POINTER_SCRATCH_RETAIN_BYTES,
    POINTER_SCRATCH_RETAIN_SEGMENTS, POINTER_SEG_SCRATCH_CAP, POINTER_STACK_INIT_CAP,
    RFC6901_SLASH_ESCAPE, RFC6901_TILDE_ESCAPE,
};
use super::super::schemas;
use super::super::types::{
    CompactParent, CompactPointerEntry, FactMiss, FrozenText, NodeFlagBits, PointerError,
    PointerLookup, PointerNode, PointerNodeIdx, PointerScratch, PointerTable, SegmentHash,
    SegmentRange, SeqIndex, SourceText, YamlBytePos, YamlNode, YamlSlice, YamlTextBuffer,
};
use super::scalar;
use core::fmt::Write as _;
use core::hash::{BuildHasher as _, Hasher as _};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;
use ryo_parser::tree::types::FlatNode;
use ryo_parser_yaml::{BlockScalarInfo, Field, NodeKind};

/// Parent link in the O(N) parent-linked RFC 6901 pointer tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParentPointer {
    /// Root pointer (`""`, zero segments).
    Root,
    /// Child of an existing `PointerNode`.
    Node(PointerNodeIdx),
}

/// Explicit JSON Pointer eligibility state for one flat YAML AST node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointerEntry {
    /// Node kind is excluded from RFC 6901 pointer projection.
    Excluded,
    /// Document/stream root pointer (`""`).
    Root,
    /// Valid RFC 6901 pointer terminating at `nodes[idx]`.
    Valid(PointerNodeIdx),
    /// Unrepresentable pointer (pair with nonscalar/missing key or any descendant).
    Unrepresentable,
}

/// Closed classification of whether a YAML node kind participates in JSON Pointer projection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PointerProjection {
    /// Node kind participates in RFC 6901 pointer projection.
    Included,
    /// Node kind is excluded from RFC 6901 pointer projection.
    Excluded,
}

/// Active ancestor frame tracked during the single linear preorder scan of `build_pointer_table`.
#[derive(Clone, Copy)]
struct AncestorFrame {
    /// Exclusive preorder end node handle of this ancestor's subtree.
    subtree_end: YamlNode,
    /// Kind of this ancestor node.
    kind: NodeKind,
    /// Pointer entry assigned to this ancestor node.
    entry: PointerEntry,
    /// Zero-based sequence element counter when `kind` is `BlockSequence` or `FlowSequence`.
    seq_index: SeqIndex,
}

/// Mutable builder state used during the single linear preorder pass of `build_pointer_table`.
struct PointerBuilder {
    /// Contiguous UTF-8 buffer storing interned escaped `"/<segment>"` slices.
    segment_buf: YamlTextBuffer,
    /// Reusable scratch buffer formatting one escaped `"/<segment>"` candidate at a time.
    seg_scratch: YamlTextBuffer,
    /// Hash index interning repeated escaped segment slices into `segment_buf`.
    intern: FxHashMap<SegmentHash, SegmentRange>,
    /// Parent-linked segment nodes in creation order.
    nodes: Vec<PointerNode>,
    /// Active ancestor frames matching the linear preorder scan.
    stack: Vec<AncestorFrame>,
}

/// Classify whether `kind` participates in the RFC 6901 JSON Pointer projection.
#[inline]
const fn pointer_projection(kind: NodeKind) -> PointerProjection {
    match kind {
        NodeKind::Anchor
        | NodeKind::AnchorName
        | NodeKind::Tag
        | NodeKind::YamlDirective
        | NodeKind::YamlVersion
        | NodeKind::TagDirective
        | NodeKind::TagHandle
        | NodeKind::TagPrefix
        | NodeKind::ReservedDirective
        | NodeKind::DirectiveName
        | NodeKind::DirectiveParameter
        | NodeKind::EscapeSequence
        | NodeKind::AliasName => PointerProjection::Excluded,
        NodeKind::Stream
        | NodeKind::Document
        | NodeKind::BlockValue
        | NodeKind::FlowValue
        | NodeKind::PlainScalar
        | NodeKind::BlockSequenceItem
        | NodeKind::BlockMapping
        | NodeKind::FlowMapping
        | NodeKind::BlockMappingPair
        | NodeKind::FlowPair
        | NodeKind::BlockSequence
        | NodeKind::FlowSequence
        | NodeKind::BlockScalar
        | NodeKind::SingleQuoteScalar
        | NodeKind::DoubleQuoteScalar
        | NodeKind::BooleanScalar
        | NodeKind::FloatScalar
        | NodeKind::IntegerScalar
        | NodeKind::NullScalar
        | NodeKind::StringScalar
        | NodeKind::Alias => PointerProjection::Included,
    }
}

impl PointerBuilder {
    /// Pop finished ancestor frames whose subtree ended at or before `current`.
    #[inline]
    fn pop_finished(&mut self, current: YamlNode) {
        while let Some(&top) = self.stack.last() {
            if top.subtree_end.0 > current.0 {
                break;
            }
            if self.stack.pop().is_none() {
                break;
            }
        }
    }

    /// Append one child pointer node under `parent_entry` using the formatted `self.seg_scratch`.
    fn push_child_segment(
        &mut self,
        parent_entry: PointerEntry,
    ) -> Result<PointerEntry, PointerError> {
        let (parent, parent_len) = match parent_entry {
            PointerEntry::Excluded => return Ok(PointerEntry::Excluded),
            PointerEntry::Unrepresentable => return Ok(PointerEntry::Unrepresentable),
            PointerEntry::Root => (CompactParent(POINTER_PARENT_ROOT), 0_u32),
            PointerEntry::Valid(idx) => {
                let Some(parent_node) = self.nodes.get(schemas::u32_to_usize(idx.0)) else {
                    return Err(PointerError::Invariant);
                };
                (CompactParent(idx.0), parent_node.total_len.0)
            }
        };
        let candidate = self.seg_scratch.0.as_str();
        let mut hasher = FxBuildHasher.build_hasher();
        hasher.write(candidate.as_bytes());
        let hash = SegmentHash(hasher.finish());
        let segment =
            if let Some(&existing) = self.intern.get(&hash)
                && self.segment_buf.0.get(
                    schemas::u32_to_usize(existing.start.0)..schemas::u32_to_usize(existing.end.0),
                ) == Some(candidate)
            {
                existing
            } else {
                let Ok(start) = u32::try_from(self.segment_buf.0.len()) else {
                    return Err(PointerError::Invariant);
                };
                self.segment_buf.0.push_str(candidate);
                let Ok(end) = u32::try_from(self.segment_buf.0.len()) else {
                    return Err(PointerError::Invariant);
                };
                let range = SegmentRange {
                    start: YamlBytePos(start),
                    end: YamlBytePos(end),
                };
                self.intern.extend([(hash, range)]);
                range
            };
        let seg_len = segment.end.0.saturating_sub(segment.start.0);
        let Some(total_len) = parent_len.checked_add(seg_len) else {
            return Err(PointerError::Invariant);
        };
        let Ok(raw_idx) = u32::try_from(self.nodes.len()) else {
            return Err(PointerError::Invariant);
        };
        if raw_idx > POINTER_MAX_NODE_IDX {
            return Err(PointerError::Invariant);
        }
        let idx = PointerNodeIdx(raw_idx);
        self.nodes.push(PointerNode {
            parent,
            segment,
            total_len: YamlBytePos(total_len),
        });
        Ok(PointerEntry::Valid(idx))
    }

    /// Format an RFC 6901 escaped key segment (`/<escaped>`) into `self.seg_scratch`.
    fn format_key_segment(&mut self, token: YamlSlice<'_>) {
        self.seg_scratch.0.clear();
        if self.seg_scratch.0.capacity() > POINTER_SEG_SCRATCH_CAP {
            self.seg_scratch.0.shrink_to(POINTER_SEG_SCRATCH_CAP);
        }
        self.seg_scratch.0.push('/');
        let raw = token.0;
        let mut chunk_start = 0_usize;
        for (idx, &byte) in raw.as_bytes().iter().enumerate() {
            let esc = match byte {
                b'~' => RFC6901_TILDE_ESCAPE,
                b'/' => RFC6901_SLASH_ESCAPE,
                _ => continue,
            };
            if let Some(chunk) = raw.get(chunk_start..idx) {
                self.seg_scratch.0.push_str(chunk);
            }
            self.seg_scratch.0.push_str(esc);
            chunk_start = idx.saturating_add(1_usize);
        }
        if let Some(tail) = raw.get(chunk_start..) {
            self.seg_scratch.0.push_str(tail);
        }
    }

    /// Format a sequence index segment (`/<index>`) into `self.seg_scratch`.
    fn format_index_segment(&mut self, index: SeqIndex) -> Result<(), PointerError> {
        self.seg_scratch.0.clear();
        if self.seg_scratch.0.capacity() > POINTER_SEG_SCRATCH_CAP {
            self.seg_scratch.0.shrink_to(POINTER_SEG_SCRATCH_CAP);
        }
        if write!(self.seg_scratch.0, "/{}", index.0).is_err() {
            return Err(PointerError::Invariant);
        }
        Ok(())
    }

    /// Compute the pointer entry for flat node `node` given the active ancestor frame on `self.stack`.
    fn resolve_node_entry(
        &mut self,
        node: YamlNode,
        flat: FlatNode<NodeKind, Field>,
        nodes: &[FlatNode<NodeKind, Field>],
        node_flag_bits: NodeFlagBits<'_>,
        block_scalars: &[BlockScalarInfo],
        source: SourceText<'_>,
    ) -> Result<PointerEntry, PointerError> {
        if pointer_projection(flat.kind()) == PointerProjection::Excluded {
            return Ok(PointerEntry::Excluded);
        }
        let Some(parent) = self.stack.last_mut() else {
            return Ok(PointerEntry::Root);
        };
        if parent.entry == PointerEntry::Excluded {
            return Ok(PointerEntry::Excluded);
        }
        let inherited = if matches!(
            parent.kind,
            NodeKind::BlockSequence | NodeKind::FlowSequence
        ) {
            let elem_idx = parent.seq_index;
            let Some(next_idx) = elem_idx.0.checked_add(1_usize) else {
                return Err(PointerError::Invariant);
            };
            parent.seq_index = SeqIndex(next_idx);
            let parent_entry = parent.entry;
            if matches!(
                parent_entry,
                PointerEntry::Unrepresentable | PointerEntry::Excluded
            ) {
                parent_entry
            } else {
                self.format_index_segment(elem_idx)?;
                self.push_child_segment(parent_entry)?
            }
        } else {
            parent.entry
        };

        if inherited == PointerEntry::Unrepresentable {
            return Ok(PointerEntry::Unrepresentable);
        }
        if !matches!(flat.kind(), NodeKind::BlockMappingPair | NodeKind::FlowPair) {
            return Ok(inherited);
        }
        let FieldChild::Single(key_node) = schemas::pair_field_child(nodes, node, Field::Key)
        else {
            return Ok(PointerEntry::Unrepresentable);
        };
        let key_text =
            match scalar::decode_scalar(nodes, node_flag_bits, block_scalars, key_node, source) {
                Ok(val) => val,
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => {
                    return Ok(PointerEntry::Unrepresentable);
                }
                Err(FactMiss::Invariant) => return Err(PointerError::Invariant),
            };
        if matches!(
            inherited,
            PointerEntry::Unrepresentable | PointerEntry::Excluded
        ) {
            return Ok(inherited);
        }
        self.format_key_segment(scalar::scalar_slice(&key_text));
        self.push_child_segment(inherited)
    }
}

/// Build the complete parent-linked RFC 6901 JSON Pointer table for `nodes` in one linear O(N) pass.
pub(in super::super) fn build_pointer_table(
    nodes: &[FlatNode<NodeKind, Field>],
    node_flag_bits: NodeFlagBits<'_>,
    block_scalars: &[BlockScalarInfo],
    source: SourceText<'_>,
) -> Result<PointerTable, PointerError> {
    let mut builder = PointerBuilder {
        segment_buf: YamlTextBuffer(String::new()),
        seg_scratch: YamlTextBuffer(String::new()),
        intern: FxHashMap::with_hasher(FxBuildHasher),
        nodes: Vec::new(),
        stack: Vec::with_capacity(POINTER_STACK_INIT_CAP),
    };
    let mut by_node = Vec::with_capacity(nodes.len());
    for (raw_idx, &flat) in nodes.iter().enumerate() {
        let Ok(idx) = u32::try_from(raw_idx) else {
            return Err(PointerError::Invariant);
        };
        let node = YamlNode(idx);
        builder.pop_finished(node);
        let entry =
            builder.resolve_node_entry(node, flat, nodes, node_flag_bits, block_scalars, source)?;
        let compact = match entry {
            PointerEntry::Excluded => CompactPointerEntry(POINTER_ENTRY_EXCLUDED),
            PointerEntry::Root => CompactPointerEntry(POINTER_ENTRY_ROOT),
            PointerEntry::Unrepresentable => CompactPointerEntry(POINTER_ENTRY_UNREPRESENTABLE),
            PointerEntry::Valid(ptr_idx) => CompactPointerEntry(ptr_idx.0),
        };
        by_node.push(compact);
        let subtree_end = u32::from(flat.subtree_end());
        if subtree_end > idx.saturating_add(1_u32) {
            builder.stack.push(AncestorFrame {
                subtree_end: YamlNode(subtree_end),
                kind: flat.kind(),
                entry,
                seq_index: SeqIndex(0_usize),
            });
        }
    }
    Ok(PointerTable {
        segment_buf: FrozenText(builder.segment_buf.0.into_boxed_str()),
        nodes: builder.nodes.into_boxed_slice(),
        by_node: by_node.into_boxed_slice(),
    })
}

/// Cap reusable pointer scratch allocations after materialization.
pub(in super::super) fn cap_pointer_scratch(scratch: &mut PointerScratch) {
    if scratch.output.0.capacity() > POINTER_SCRATCH_RETAIN_BYTES {
        scratch.output.0.clear();
        scratch.output.0.shrink_to(POINTER_SCRATCH_RETAIN_BYTES);
    }
    if scratch.segments.capacity() > POINTER_SCRATCH_RETAIN_SEGMENTS {
        scratch.segments.clear();
        scratch.segments.shrink_to(POINTER_SCRATCH_RETAIN_SEGMENTS);
    }
}

/// Materialize the exact RFC 6901 JSON Pointer for `node` into caller-managed reusable `scratch`.
#[inline]
pub(in super::super) fn resolve_pointer<'s>(
    table: &'s PointerTable,
    node: YamlNode,
    scratch: &'s mut PointerScratch,
) -> Result<PointerLookup<YamlSlice<'s>>, PointerError> {
    let Some(&compact) = table.by_node.get(schemas::u32_to_usize(node.0)) else {
        return Ok(PointerLookup::Absent);
    };
    let leaf_idx = if compact.0 == POINTER_ENTRY_EXCLUDED {
        return Ok(PointerLookup::Absent);
    } else if compact.0 == POINTER_ENTRY_ROOT {
        return Ok(PointerLookup::Found(YamlSlice(EMPTY_TEXT)));
    } else if compact.0 == POINTER_ENTRY_UNREPRESENTABLE {
        return Ok(PointerLookup::Unrepresentable);
    } else {
        PointerNodeIdx(compact.0)
    };
    let Some(&leaf) = table.nodes.get(schemas::u32_to_usize(leaf_idx.0)) else {
        return Err(PointerError::Invariant);
    };

    scratch.segments.clear();
    scratch.output.0.clear();
    let mut remaining = table.nodes.len();
    let mut cursor = ParentPointer::Node(leaf_idx);
    while let ParentPointer::Node(node_idx) = cursor {
        let Some(next_remaining) = remaining.checked_sub(1_usize) else {
            return Err(PointerError::Invariant);
        };
        remaining = next_remaining;
        let Some(pointer_node) = table.nodes.get(schemas::u32_to_usize(node_idx.0)) else {
            return Err(PointerError::Invariant);
        };
        scratch.segments.push(pointer_node.segment);
        cursor = if pointer_node.parent.0 == POINTER_PARENT_ROOT {
            ParentPointer::Root
        } else {
            ParentPointer::Node(PointerNodeIdx(pointer_node.parent.0))
        };
    }

    let expected_len = schemas::u32_to_usize(leaf.total_len.0);
    scratch.output.0.reserve(expected_len);
    for seg in scratch.segments.iter().rev() {
        let start = schemas::u32_to_usize(seg.start.0);
        let end = schemas::u32_to_usize(seg.end.0);
        let Some(text) = table.segment_buf.0.get(start..end) else {
            return Err(PointerError::Invariant);
        };
        scratch.output.0.push_str(text);
    }
    if scratch.output.0.len() != expected_len {
        return Err(PointerError::Invariant);
    }
    Ok(PointerLookup::Found(YamlSlice(scratch.output.0.as_str())))
}
