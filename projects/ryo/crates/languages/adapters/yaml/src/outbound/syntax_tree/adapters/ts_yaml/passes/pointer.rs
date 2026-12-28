//! Lazy O(N) parent-linked RFC 6901 JSON Pointer (`QualifiedName`) table over flat YAML nodes.

use super::super::schemas;
use super::super::types::{FactMiss, FlatYamlNode, SourceText, YamlNode};
use super::facts;
use core::cell::RefCell;
use core::fmt::Write as _;
use core::hash::{BuildHasher as _, Hasher as _};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;
use ryo_parser_yaml::{YamlBlockScalarInfo, YamlField, YamlNodeKind};

/// Initial ancestor stack capacity during linear preorder pointer table construction.
const STACK_INIT_CAP: usize = 64_usize;

/// Upper bound on scratch UTF-8 output buffer retained between pointer materializations.
const SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Upper bound on scratch segment-stack slots retained between pointer materializations.
const SCRATCH_RETAIN_SEGMENTS: usize = 128_usize;

/// Sentinel encoding `PointerEntry::Excluded` inside a 4-byte [`CompactPointerEntry`].
const ENTRY_EXCLUDED: u32 = u32::MAX;

/// Sentinel encoding `PointerEntry::Root` inside a 4-byte [`CompactPointerEntry`].
const ENTRY_ROOT: u32 = u32::MAX - 1_u32;

/// Sentinel encoding `PointerEntry::Unrepresentable` inside a 4-byte [`CompactPointerEntry`].
const ENTRY_UNREPRESENTABLE: u32 = u32::MAX - 2_u32;

/// Maximum valid dense [`PointerNodeIdx`] representable without colliding with sentinels.
const MAX_POINTER_NODE_IDX: u32 = u32::MAX - 3_u32;

/// Sentinel encoding `ParentPointer::Root` inside a 4-byte [`CompactParent`].
const PARENT_ROOT: u32 = u32::MAX;

/// Explicit internal invariant failure during pointer table build or materialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct PointerInvariantError;

/// Compact 4-byte dense index into [`PointerTable::nodes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PointerNodeIdx(u32);

/// Parent link in the O(N) parent-linked RFC 6901 pointer tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParentPointer {
    /// Root pointer (`""`, zero segments).
    Root,
    /// Child of an existing [`PointerNode`].
    Node(PointerNodeIdx),
}

/// Compact 4-byte encoding of [`ParentPointer`] (`PARENT_ROOT` = `Root`, otherwise `Node(idx)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CompactParent(u32);

impl CompactParent {
    /// Pack a [`ParentPointer`] into 4 bytes.
    #[inline]
    const fn encode(parent: ParentPointer) -> Self {
        match parent {
            ParentPointer::Root => Self(PARENT_ROOT),
            ParentPointer::Node(idx) => Self(idx.0),
        }
    }

    /// Unpack into a closed [`ParentPointer`] enum.
    #[inline]
    const fn decode(self) -> ParentPointer {
        if self.0 == PARENT_ROOT {
            ParentPointer::Root
        } else {
            ParentPointer::Node(PointerNodeIdx(self.0))
        }
    }
}

/// Compact 8-byte half-open UTF-8 byte range inside [`PointerTable::segment_buf`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SegmentRange {
    /// Inclusive start byte offset in `segment_buf`.
    start: u32,
    /// Exclusive end byte offset in `segment_buf`.
    end: u32,
}

/// Compact 16-byte segment node in the parent-linked RFC 6901 pointer tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PointerNode {
    /// Parent pointer node (or root).
    parent: CompactParent,
    /// Interned escaped `"/<segment>"` slice inside `segment_buf`.
    segment: SegmentRange,
    /// Total materialized UTF-8 byte length from root to this node.
    total_len: u32,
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

/// Compact 4-byte encoding of [`PointerEntry`] stored densely per flat YAML AST node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CompactPointerEntry(u32);

impl CompactPointerEntry {
    /// Pack a [`PointerEntry`] into 4 bytes.
    #[inline]
    const fn encode(entry: PointerEntry) -> Self {
        match entry {
            PointerEntry::Excluded => Self(ENTRY_EXCLUDED),
            PointerEntry::Root => Self(ENTRY_ROOT),
            PointerEntry::Unrepresentable => Self(ENTRY_UNREPRESENTABLE),
            PointerEntry::Valid(idx) => Self(idx.0),
        }
    }

    /// Unpack into a closed [`PointerEntry`] enum.
    #[inline]
    const fn decode(self) -> PointerEntry {
        if self.0 == ENTRY_EXCLUDED {
            PointerEntry::Excluded
        } else if self.0 == ENTRY_ROOT {
            PointerEntry::Root
        } else if self.0 == ENTRY_UNREPRESENTABLE {
            PointerEntry::Unrepresentable
        } else {
            PointerEntry::Valid(PointerNodeIdx(self.0))
        }
    }
}

/// Closed outcome of looking up one YAML node's RFC 6901 JSON Pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum PointerLookup<T> {
    /// Node kind is excluded from the JSON Pointer projection (e.g. anchor, tag, or directive).
    Absent,
    /// Node belongs to a mapping pair whose key cannot be represented as a JSON Pointer segment.
    Unrepresentable,
    /// Exact RFC 6901 JSON Pointer value produced by the caller's inspection closure.
    Found(T),
}

/// Closed classification of whether a YAML node kind participates in JSON Pointer projection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PointerProjection {
    /// Node kind participates in RFC 6901 pointer projection.
    Included,
    /// Node kind is excluded from RFC 6901 pointer projection.
    Excluded,
}

/// Active ancestor frame tracked during the single linear preorder scan of [`PointerTable::build`].
#[derive(Clone, Copy)]
struct AncestorFrame {
    /// Exclusive preorder end index of this ancestor's subtree.
    subtree_end: u32,
    /// Kind of this ancestor node.
    kind: YamlNodeKind,
    /// Pointer entry assigned to this ancestor node.
    entry: PointerEntry,
    /// Zero-based sequence element counter when `kind` is `BlockSequence` or `FlowSequence`.
    seq_index: usize,
}

/// Mutable builder state used during the single linear preorder pass of [`PointerTable::build`].
struct PointerBuilder {
    /// Contiguous UTF-8 buffer storing interned escaped `"/<segment>"` slices.
    segment_buf: String,
    /// Reusable scratch buffer formatting one escaped `"/<segment>"` candidate at a time.
    seg_scratch: String,
    /// Hash index interning repeated escaped segment slices into `segment_buf`.
    intern: FxHashMap<u64, SegmentRange>,
    /// Parent-linked segment nodes in creation order.
    nodes: Vec<PointerNode>,
    /// Active ancestor frames matching the linear preorder scan.
    stack: Vec<AncestorFrame>,
}

/// Reusable scratch buffers for on-demand pointer materialization without per-call allocation.
struct PointerScratch {
    /// Bottom-up segment ranges collected from leaf to root, written in reverse.
    segments: Vec<SegmentRange>,
    /// Reused UTF-8 materialization buffer.
    output: String,
}

impl PointerScratch {
    /// Allocate an empty scratch buffer set for pointer materialization.
    const fn empty() -> Self {
        Self {
            segments: Vec::new(),
            output: String::new(),
        }
    }
}

/// Lazily constructed O(N) parent-linked RFC 6901 JSON Pointer lookup table indexed directly by `YamlNode`.
pub(in super::super) struct PointerTable {
    /// Contiguous UTF-8 storage for all distinct interned escaped `"/<segment>"` slices.
    segment_buf: Box<str>,
    /// Parent-linked segment tree (`O(N)` 16-byte nodes even for depth-N nested sequences).
    nodes: Box<[PointerNode]>,
    /// Dense 4-byte slice indexed by preorder `YamlNode(idx)` storing each node's pointer entry.
    by_node: Box<[CompactPointerEntry]>,
    /// Reusable per-file scratch buffers for on-demand pointer materialization.
    scratch: RefCell<PointerScratch>,
}

/// Classify whether `kind` participates in the RFC 6901 JSON Pointer projection.
#[inline]
const fn pointer_projection(kind: YamlNodeKind) -> PointerProjection {
    match kind {
        YamlNodeKind::Anchor
        | YamlNodeKind::AnchorName
        | YamlNodeKind::Tag
        | YamlNodeKind::YamlDirective
        | YamlNodeKind::YamlVersion
        | YamlNodeKind::TagDirective
        | YamlNodeKind::TagHandle
        | YamlNodeKind::TagPrefix
        | YamlNodeKind::ReservedDirective
        | YamlNodeKind::DirectiveName
        | YamlNodeKind::DirectiveParameter
        | YamlNodeKind::EscapeSequence
        | YamlNodeKind::AliasName => PointerProjection::Excluded,
        YamlNodeKind::Stream
        | YamlNodeKind::Document
        | YamlNodeKind::BlockValue
        | YamlNodeKind::FlowValue
        | YamlNodeKind::PlainScalar
        | YamlNodeKind::BlockSequenceItem
        | YamlNodeKind::BlockMapping
        | YamlNodeKind::FlowMapping
        | YamlNodeKind::BlockMappingPair
        | YamlNodeKind::FlowPair
        | YamlNodeKind::BlockSequence
        | YamlNodeKind::FlowSequence
        | YamlNodeKind::BlockScalar
        | YamlNodeKind::SingleQuoteScalar
        | YamlNodeKind::DoubleQuoteScalar
        | YamlNodeKind::BooleanScalar
        | YamlNodeKind::FloatScalar
        | YamlNodeKind::IntegerScalar
        | YamlNodeKind::NullScalar
        | YamlNodeKind::StringScalar
        | YamlNodeKind::Alias => PointerProjection::Included,
    }
}

impl PointerBuilder {
    /// Initialize a pointer table builder with bounded starting capacities.
    fn new() -> Self {
        Self {
            segment_buf: String::new(),
            seg_scratch: String::new(),
            intern: FxHashMap::default(),
            nodes: Vec::new(),
            stack: Vec::with_capacity(STACK_INIT_CAP),
        }
    }

    /// Pop finished ancestor frames whose subtree ended at or before `current_idx`.
    #[inline]
    fn pop_finished(&mut self, current_idx: u32) {
        while let Some(&top) = self.stack.last() {
            if top.subtree_end > current_idx {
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
    ) -> Result<PointerEntry, PointerInvariantError> {
        let (parent, parent_len) = match parent_entry {
            PointerEntry::Excluded => return Ok(PointerEntry::Excluded),
            PointerEntry::Unrepresentable => return Ok(PointerEntry::Unrepresentable),
            PointerEntry::Root => (ParentPointer::Root, 0_u32),
            PointerEntry::Valid(idx) => {
                let Some(parent_node) = self.nodes.get(schemas::u32_to_usize(idx.0)) else {
                    return Err(PointerInvariantError);
                };
                (ParentPointer::Node(idx), parent_node.total_len)
            }
        };
        let candidate = self.seg_scratch.as_str();
        let mut hasher = FxBuildHasher.build_hasher();
        hasher.write(candidate.as_bytes());
        let hash = hasher.finish();
        let segment = if let Some(&existing) = self.intern.get(&hash)
            && self
                .segment_buf
                .get(schemas::u32_to_usize(existing.start)..schemas::u32_to_usize(existing.end))
                == Some(candidate)
        {
            existing
        } else {
            let Ok(start) = u32::try_from(self.segment_buf.len()) else {
                return Err(PointerInvariantError);
            };
            self.segment_buf.push_str(candidate);
            let Ok(end) = u32::try_from(self.segment_buf.len()) else {
                return Err(PointerInvariantError);
            };
            let range = SegmentRange { start, end };
            self.intern.extend([(hash, range)]);
            range
        };
        let seg_len = segment.end.saturating_sub(segment.start);
        let Some(total_len) = parent_len.checked_add(seg_len) else {
            return Err(PointerInvariantError);
        };
        let Ok(raw_idx) = u32::try_from(self.nodes.len()) else {
            return Err(PointerInvariantError);
        };
        if raw_idx > MAX_POINTER_NODE_IDX {
            return Err(PointerInvariantError);
        }
        let idx = PointerNodeIdx(raw_idx);
        self.nodes.push(PointerNode {
            parent: CompactParent::encode(parent),
            segment,
            total_len,
        });
        Ok(PointerEntry::Valid(idx))
    }

    /// Push a mapping key segment (`/<escaped token>`) under `parent_entry`.
    fn push_key(
        &mut self,
        parent_entry: PointerEntry,
        token: &str,
    ) -> Result<PointerEntry, PointerInvariantError> {
        if matches!(
            parent_entry,
            PointerEntry::Unrepresentable | PointerEntry::Excluded
        ) {
            return Ok(parent_entry);
        }
        self.seg_scratch.clear();
        self.seg_scratch.shrink_to(256_usize);
        self.seg_scratch.push('/');
        if token.as_bytes().contains(&b'~') || token.as_bytes().contains(&b'/') {
            for ch in token.chars() {
                match ch {
                    '~' => self.seg_scratch.push_str("~0"),
                    '/' => self.seg_scratch.push_str("~1"),
                    other => self.seg_scratch.push(other),
                }
            }
        } else {
            self.seg_scratch.push_str(token);
        }
        self.push_child_segment(parent_entry)
    }

    /// Push a sequence index segment (`/<index>`) under `parent_entry`.
    fn push_index(
        &mut self,
        parent_entry: PointerEntry,
        index: usize,
    ) -> Result<PointerEntry, PointerInvariantError> {
        if matches!(
            parent_entry,
            PointerEntry::Unrepresentable | PointerEntry::Excluded
        ) {
            return Ok(parent_entry);
        }
        self.seg_scratch.clear();
        self.seg_scratch.shrink_to(256_usize);
        if write!(self.seg_scratch, "/{index}").is_err() {
            return Err(PointerInvariantError);
        }
        self.push_child_segment(parent_entry)
    }

    /// Compute the pointer entry for flat node `idx` given the active ancestor frame on `self.stack`.
    fn resolve_node_entry(
        &mut self,
        idx: u32,
        flat: FlatYamlNode,
        nodes: &[FlatYamlNode],
        node_flag_bits: &[u64],
        block_scalars: &[YamlBlockScalarInfo],
        source: SourceText<'_>,
    ) -> Result<PointerEntry, PointerInvariantError> {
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
            YamlNodeKind::BlockSequence | YamlNodeKind::FlowSequence
        ) {
            let elem_idx = parent.seq_index;
            let Some(next_idx) = elem_idx.checked_add(1_usize) else {
                return Err(PointerInvariantError);
            };
            parent.seq_index = next_idx;
            let parent_entry = parent.entry;
            self.push_index(parent_entry, elem_idx)?
        } else {
            parent.entry
        };

        if inherited == PointerEntry::Unrepresentable {
            return Ok(PointerEntry::Unrepresentable);
        }
        if !matches!(
            flat.kind(),
            YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair
        ) {
            return Ok(inherited);
        }
        let FieldChild::Single(key_node) = schemas::pair_field_child(nodes, idx, YamlField::Key)
        else {
            return Ok(PointerEntry::Unrepresentable);
        };
        let key_text =
            match facts::decode_scalar(nodes, node_flag_bits, block_scalars, key_node.0, source) {
                Ok(val) => val,
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => {
                    return Ok(PointerEntry::Unrepresentable);
                }
                Err(FactMiss::Invariant) => return Err(PointerInvariantError),
            };
        self.push_key(inherited, key_text.as_str())
    }
}

impl PointerTable {
    /// Build the complete parent-linked RFC 6901 JSON Pointer table for `nodes` in one linear O(N) pass.
    pub(in super::super) fn build(
        nodes: &[FlatYamlNode],
        node_flag_bits: &[u64],
        block_scalars: &[YamlBlockScalarInfo],
        source: SourceText<'_>,
    ) -> Result<Self, PointerInvariantError> {
        let mut builder = PointerBuilder::new();
        let mut by_node = Vec::with_capacity(nodes.len());
        for (raw_idx, &flat) in nodes.iter().enumerate() {
            let Ok(idx) = u32::try_from(raw_idx) else {
                return Err(PointerInvariantError);
            };
            builder.pop_finished(idx);
            let entry = builder.resolve_node_entry(
                idx,
                flat,
                nodes,
                node_flag_bits,
                block_scalars,
                source,
            )?;
            by_node.push(CompactPointerEntry::encode(entry));
            let subtree_end = u32::from(flat.subtree_end());
            if subtree_end > idx.saturating_add(1_u32) {
                builder.stack.push(AncestorFrame {
                    subtree_end,
                    kind: flat.kind(),
                    entry,
                    seq_index: 0_usize,
                });
            }
        }
        Ok(Self {
            segment_buf: builder.segment_buf.into_boxed_str(),
            nodes: builder.nodes.into_boxed_slice(),
            by_node: by_node.into_boxed_slice(),
            scratch: RefCell::new(PointerScratch::empty()),
        })
    }

    /// Materialize the pointer for `leaf_idx` into `local` without borrowing `self.scratch`.
    fn fill_pointer(
        &self,
        leaf_idx: PointerNodeIdx,
        leaf: PointerNode,
        local: &mut PointerScratch,
    ) -> Result<(), PointerInvariantError> {
        let PointerScratch { segments, output } = local;
        segments.clear();
        output.clear();

        let mut remaining = self.nodes.len();
        let mut cursor = ParentPointer::Node(leaf_idx);
        while let ParentPointer::Node(node_idx) = cursor {
            let Some(next_remaining) = remaining.checked_sub(1_usize) else {
                return Err(PointerInvariantError);
            };
            remaining = next_remaining;
            let Some(pointer_node) = self.nodes.get(schemas::u32_to_usize(node_idx.0)) else {
                return Err(PointerInvariantError);
            };
            segments.push(pointer_node.segment);
            cursor = pointer_node.parent.decode();
        }

        let expected_len = schemas::u32_to_usize(leaf.total_len);
        output.reserve(expected_len);
        for seg in segments.iter().rev() {
            let start = schemas::u32_to_usize(seg.start);
            let end = schemas::u32_to_usize(seg.end);
            let Some(text) = self.segment_buf.get(start..end) else {
                return Err(PointerInvariantError);
            };
            output.push_str(text);
        }
        if output.len() != expected_len {
            return Err(PointerInvariantError);
        }
        Ok(())
    }

    /// Cap reusable pointer scratch allocations and restore into `self.scratch`.
    fn restore_scratch(&self, mut local: PointerScratch) {
        if local.output.capacity() > SCRATCH_RETAIN_BYTES {
            local.output.clear();
            local.output.shrink_to(SCRATCH_RETAIN_BYTES);
        }
        if local.segments.capacity() > SCRATCH_RETAIN_SEGMENTS {
            local.segments.clear();
            local.segments.shrink_to(SCRATCH_RETAIN_SEGMENTS);
        }
        let mut slot = self.scratch.borrow_mut();
        if local.output.capacity() >= slot.output.capacity() {
            *slot = local;
        }
    }

    /// Materialize the exact RFC 6901 JSON Pointer for `node` into reusable scratch without holding a `RefCell` borrow across `inspect`.
    #[inline]
    pub(in super::super) fn with_pointer<R>(
        &self,
        node: YamlNode,
        inspect: impl FnOnce(&str) -> R,
    ) -> Result<PointerLookup<R>, PointerInvariantError> {
        let Some(&compact) = self.by_node.get(schemas::u32_to_usize(node.0)) else {
            return Ok(PointerLookup::Absent);
        };
        let leaf_idx = match compact.decode() {
            PointerEntry::Excluded => return Ok(PointerLookup::Absent),
            PointerEntry::Root => return Ok(PointerLookup::Found(inspect(""))),
            PointerEntry::Unrepresentable => return Ok(PointerLookup::Unrepresentable),
            PointerEntry::Valid(idx) => idx,
        };
        let Some(&leaf) = self.nodes.get(schemas::u32_to_usize(leaf_idx.0)) else {
            return Err(PointerInvariantError);
        };
        let mut local = {
            let mut slot = self.scratch.borrow_mut();
            core::mem::replace(&mut *slot, PointerScratch::empty())
        };
        let filled = self.fill_pointer(leaf_idx, leaf, &mut local);
        let outcome = match filled {
            Ok(()) => Ok(PointerLookup::Found(inspect(local.output.as_str()))),
            Err(err) => Err(err),
        };
        self.restore_scratch(local);
        outcome
    }

    /// Return `(node_count, interned_segment_bytes)` for asymptotic memory/node-count tests.
    #[cfg(test)]
    pub(in super::super) const fn stats(&self) -> (usize, usize) {
        (self.nodes.len(), self.segment_buf.len())
    }
}
