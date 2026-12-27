//! Lazy O(N) parent-linked RFC 6901 JSON Pointer (`QualifiedName`) table for YAML 1.2 trees.

use super::super::schemas;
use super::super::types::{FactMiss, MappedNode, SourceText, YamlGrammarTables};
use super::facts;
use crate::domain::nodes::types::Node;
use core::cell::RefCell;
use core::fmt::Write as _;
use core::hash::{BuildHasher as _, Hasher as _};
use rustc_hash::{FxBuildHasher, FxHashMap};
use tree_sitter::{Node as TsNode, TreeCursor};

/// Initial DFS stack capacity for pointer table construction.
const DFS_STACK_INIT_CAP: usize = 64_usize;

/// Upper bound on scratch UTF-8 output buffer retained between pointer materializations.
const SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Upper bound on scratch segment-stack slots retained between pointer materializations.
const SCRATCH_RETAIN_SEGMENTS: usize = 128_usize;

/// Explicit internal invariant failure during pointer table build or materialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct PointerInvariantError;

/// Dense index into [`PointerTable::nodes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PointerNodeIdx(usize);

/// Parent link in the O(N) parent-linked RFC 6901 pointer tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParentPointer {
    /// Root pointer (`""`, zero segments).
    Root,
    /// Child of an existing [`PointerNode`].
    Node(PointerNodeIdx),
}

/// Half-open UTF-8 byte range inside [`PointerTable::segment_buf`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SegmentRange {
    /// Inclusive start byte offset in `segment_buf`.
    start: usize,
    /// Exclusive end byte offset in `segment_buf`.
    end: usize,
}

/// One segment node in the parent-linked RFC 6901 pointer tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PointerNode {
    /// Parent pointer node (or root).
    parent: ParentPointer,
    /// Interned escaped `"/<segment>"` slice inside `segment_buf`.
    segment: SegmentRange,
    /// Total materialized UTF-8 byte length from root to this node.
    total_len: usize,
    /// Segment depth from root (1 for direct children of root).
    depth: usize,
}

/// Explicit JSON Pointer eligibility state for one YAML AST node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointerEntry {
    /// Document/stream root pointer (`""`).
    Root,
    /// Valid RFC 6901 pointer terminating at `nodes[idx]`.
    Valid(PointerNodeIdx),
    /// Unrepresentable pointer (pair with nonscalar/missing/overflow key or any descendant).
    Unrepresentable,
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

/// Pending DFS frame for single-pass RFC 6901 pointer construction.
struct WalkFrame<'tree> {
    /// Live `tree-sitter-yaml` node handle.
    node: TsNode<'tree>,
    /// Mapped YAML AST kind of `node`.
    kind: Node,
    /// Inherited parent pointer eligibility state.
    parent_entry: PointerEntry,
}

/// Mutable builder state used during the single linear DFS pass of [`PointerTable::build`].
struct PointerBuilder {
    /// Contiguous UTF-8 buffer storing interned escaped `"/<segment>"` slices.
    segment_buf: String,
    /// Reusable scratch buffer formatting one escaped `"/<segment>"` candidate at a time.
    seg_scratch: String,
    /// Hash index interning repeated escaped segment slices into `segment_buf`.
    intern: FxHashMap<u64, SegmentRange>,
    /// Parent-linked segment nodes in creation order.
    nodes: Vec<PointerNode>,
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

/// Lazily constructed O(N) parent-linked RFC 6901 JSON Pointer lookup table for one YAML file.
pub(in super::super) struct PointerTable {
    /// Contiguous UTF-8 storage for all distinct interned escaped `"/<segment>"` slices.
    segment_buf: Box<str>,
    /// Parent-linked segment tree (`O(N)` nodes even for depth-N nested sequences).
    nodes: Box<[PointerNode]>,
    /// Map from `tree_sitter::Node::id()` to its explicit pointer eligibility entry.
    by_node_id: FxHashMap<usize, PointerEntry>,
    /// Reusable per-file scratch buffers for on-demand pointer materialization.
    scratch: RefCell<PointerScratch>,
}

/// Classify whether `kind` participates in the RFC 6901 JSON Pointer projection.
const fn pointer_projection(kind: Node) -> PointerProjection {
    match kind {
        Node::Anchor
        | Node::AnchorName
        | Node::Tag
        | Node::YamlDirective
        | Node::YamlVersion
        | Node::TagDirective
        | Node::TagHandle
        | Node::TagPrefix
        | Node::ReservedDirective
        | Node::DirectiveName
        | Node::DirectiveParameter
        | Node::EscapeSequence
        | Node::AliasName => PointerProjection::Excluded,
        Node::Stream
        | Node::Document
        | Node::BlockValue
        | Node::FlowValue
        | Node::PlainScalar
        | Node::BlockSequenceItem
        | Node::BlockMapping
        | Node::FlowMapping
        | Node::BlockMappingPair
        | Node::FlowPair
        | Node::BlockSequence
        | Node::FlowSequence
        | Node::BlockScalar
        | Node::SingleQuoteScalar
        | Node::DoubleQuoteScalar
        | Node::BooleanScalar
        | Node::FloatScalar
        | Node::IntegerScalar
        | Node::NullScalar
        | Node::StringScalar
        | Node::TimestampScalar
        | Node::Alias => PointerProjection::Included,
    }
}

/// Compute a fast deterministic 64-bit hash of one escaped segment string.
#[inline]
fn hash_segment(text: &str) -> u64 {
    let mut hasher = FxBuildHasher.build_hasher();
    hasher.write(text.as_bytes());
    hasher.finish()
}

impl PointerBuilder {
    /// Initialize a pointer table builder with bounded starting capacities.
    fn new() -> Self {
        Self {
            segment_buf: String::new(),
            seg_scratch: String::new(),
            intern: FxHashMap::default(),
            nodes: Vec::new(),
        }
    }

    /// Intern `self.seg_scratch` into `self.segment_buf` and return its [`SegmentRange`].
    fn intern_scratch(&mut self) -> SegmentRange {
        let candidate = self.seg_scratch.as_str();
        let hash = hash_segment(candidate);
        if let Some(&existing) = self.intern.get(&hash)
            && self.segment_buf.get(existing.start..existing.end) == Some(candidate)
        {
            return existing;
        }
        let start = self.segment_buf.len();
        self.segment_buf.push_str(candidate);
        let range = SegmentRange {
            start,
            end: self.segment_buf.len(),
        };
        self.intern.extend([(hash, range)]);
        range
    }

    /// Append one child pointer node under `parent_entry` using the formatted `self.seg_scratch`.
    fn push_child_segment(
        &mut self,
        parent_entry: PointerEntry,
    ) -> Result<PointerEntry, PointerInvariantError> {
        let (parent, parent_len, parent_depth) = match parent_entry {
            PointerEntry::Unrepresentable => return Ok(PointerEntry::Unrepresentable),
            PointerEntry::Root => (ParentPointer::Root, 0_usize, 0_usize),
            PointerEntry::Valid(idx) => {
                let Some(parent_node) = self.nodes.get(idx.0) else {
                    return Err(PointerInvariantError);
                };
                (
                    ParentPointer::Node(idx),
                    parent_node.total_len,
                    parent_node.depth,
                )
            }
        };
        let segment = self.intern_scratch();
        let seg_len = segment.end.saturating_sub(segment.start);
        let Some(total_len) = parent_len.checked_add(seg_len) else {
            return Err(PointerInvariantError);
        };
        let Some(depth) = parent_depth.checked_add(1_usize) else {
            return Err(PointerInvariantError);
        };
        let idx = PointerNodeIdx(self.nodes.len());
        self.nodes.push(PointerNode {
            parent,
            segment,
            total_len,
            depth,
        });
        Ok(PointerEntry::Valid(idx))
    }

    /// Push a mapping key segment (`/<escaped token>`) under `parent_entry`.
    fn push_key(
        &mut self,
        parent_entry: PointerEntry,
        token: &str,
    ) -> Result<PointerEntry, PointerInvariantError> {
        if parent_entry == PointerEntry::Unrepresentable {
            return Ok(PointerEntry::Unrepresentable);
        }
        self.seg_scratch.clear();
        self.seg_scratch.shrink_to(256_usize);
        self.seg_scratch.push('/');
        if token
            .as_bytes()
            .iter()
            .any(|&byte| byte == b'~' || byte == b'/')
        {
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
        if parent_entry == PointerEntry::Unrepresentable {
            return Ok(PointerEntry::Unrepresentable);
        }
        self.seg_scratch.clear();
        self.seg_scratch.shrink_to(256_usize);
        if write!(self.seg_scratch, "/{index}").is_err() {
            return Err(PointerInvariantError);
        }
        self.push_child_segment(parent_entry)
    }
}

/// Push transparent wrapper children onto `stack` sharing `entry`.
fn push_transparent_children<'tree>(
    parent: TsNode<'tree>,
    entry: PointerEntry,
    tables: &YamlGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    stack: &mut Vec<WalkFrame<'tree>>,
) {
    cursor.reset(parent);
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let child = cursor.node();
        if let MappedNode::Known(child_kind) = schemas::kind_of(child, tables)
            && pointer_projection(child_kind) == PointerProjection::Included
        {
            stack.push(WalkFrame {
                node: child,
                kind: child_kind,
                parent_entry: entry,
            });
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}

/// Push mapping pair children onto `stack` sharing `entry`.
fn push_mapping_children<'tree>(
    parent: TsNode<'tree>,
    entry: PointerEntry,
    tables: &YamlGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    stack: &mut Vec<WalkFrame<'tree>>,
) {
    cursor.reset(parent);
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let child = cursor.node();
        if let MappedNode::Known(child_kind) = schemas::kind_of(child, tables)
            && matches!(child_kind, Node::BlockMappingPair | Node::FlowPair)
        {
            stack.push(WalkFrame {
                node: child,
                kind: child_kind,
                parent_entry: entry,
            });
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}

/// Push a mapping pair's `key` and `value` field children onto `stack` sharing `entry`.
fn push_pair_children<'tree>(
    pair: TsNode<'tree>,
    entry: PointerEntry,
    tables: &YamlGrammarTables,
    stack: &mut Vec<WalkFrame<'tree>>,
) {
    let key_child = pair.child_by_field_id(tables.key_field_id);
    let val_child = pair.child_by_field_id(tables.value_field_id);
    if let Some(key_node) = key_child
        && let MappedNode::Known(key_kind) = schemas::kind_of(key_node, tables)
        && pointer_projection(key_kind) == PointerProjection::Included
    {
        stack.push(WalkFrame {
            node: key_node,
            kind: key_kind,
            parent_entry: entry,
        });
    }
    if let Some(val_node) = val_child
        && key_child.is_none_or(|key_node| key_node.id() != val_node.id())
        && let MappedNode::Known(val_kind) = schemas::kind_of(val_node, tables)
        && pointer_projection(val_kind) == PointerProjection::Included
    {
        stack.push(WalkFrame {
            node: val_node,
            kind: val_kind,
            parent_entry: entry,
        });
    }
}

/// Push sequence element children onto `stack` with zero-based indices excluding anchors and tags.
fn push_sequence_children<'tree>(
    sequence: TsNode<'tree>,
    entry: PointerEntry,
    tables: &YamlGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    builder: &mut PointerBuilder,
    stack: &mut Vec<WalkFrame<'tree>>,
) -> Result<(), PointerInvariantError> {
    cursor.reset(sequence);
    if !cursor.goto_first_child() {
        return Ok(());
    }
    let mut index = 0_usize;
    loop {
        let child = cursor.node();
        if let MappedNode::Known(child_kind) = schemas::kind_of(child, tables)
            && !matches!(child_kind, Node::Anchor | Node::Tag)
        {
            if pointer_projection(child_kind) == PointerProjection::Included {
                let elem_entry = builder.push_index(entry, index)?;
                stack.push(WalkFrame {
                    node: child,
                    kind: child_kind,
                    parent_entry: elem_entry,
                });
            }
            let Some(next_index) = index.checked_add(1_usize) else {
                return Err(PointerInvariantError);
            };
            index = next_index;
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    Ok(())
}

/// Compute the pointer entry for `frame`, propagating unrepresentable keys through subtrees.
fn frame_pointer_entry(
    frame: &WalkFrame<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    builder: &mut PointerBuilder,
) -> Result<PointerEntry, PointerInvariantError> {
    if frame.parent_entry == PointerEntry::Unrepresentable {
        return Ok(PointerEntry::Unrepresentable);
    }
    if !matches!(frame.kind, Node::BlockMappingPair | Node::FlowPair) {
        return Ok(frame.parent_entry);
    }
    let Some(key_node) = frame.node.child_by_field_id(tables.key_field_id) else {
        return Ok(PointerEntry::Unrepresentable);
    };
    let key_text = match facts::decode_scalar(key_node, source, tables) {
        Ok(val) => val,
        Err(FactMiss::Inapplicable | FactMiss::Overflow) => {
            return Ok(PointerEntry::Unrepresentable);
        }
    };
    builder.push_key(frame.parent_entry, key_text.as_str())
}

impl PointerTable {
    /// Build the complete parent-linked RFC 6901 JSON Pointer table for `root` in one linear O(N) pass.
    pub(in super::super) fn build(
        root: TsNode<'_>,
        source: SourceText<'_>,
        tables: &YamlGrammarTables,
    ) -> Result<Self, PointerInvariantError> {
        let mut by_node_id = FxHashMap::default();
        let MappedNode::Known(root_kind) = schemas::kind_of(root, tables) else {
            return Ok(Self {
                segment_buf: Box::from(""),
                nodes: Vec::new().into_boxed_slice(),
                by_node_id,
                scratch: RefCell::new(PointerScratch::empty()),
            });
        };
        if pointer_projection(root_kind) == PointerProjection::Excluded {
            return Ok(Self {
                segment_buf: Box::from(""),
                nodes: Vec::new().into_boxed_slice(),
                by_node_id,
                scratch: RefCell::new(PointerScratch::empty()),
            });
        }

        let mut builder = PointerBuilder::new();
        let mut cursor = root.walk();
        let mut stack = Vec::with_capacity(DFS_STACK_INIT_CAP);
        stack.push(WalkFrame {
            node: root,
            kind: root_kind,
            parent_entry: PointerEntry::Root,
        });

        while let Some(frame) = stack.pop() {
            let cur_entry = frame_pointer_entry(&frame, source, tables, &mut builder)?;
            by_node_id.extend([(frame.node.id(), cur_entry)]);
            match frame.kind {
                Node::Stream
                | Node::Document
                | Node::BlockValue
                | Node::FlowValue
                | Node::PlainScalar
                | Node::BlockSequenceItem => {
                    push_transparent_children(
                        frame.node,
                        cur_entry,
                        tables,
                        &mut cursor,
                        &mut stack,
                    );
                }
                Node::BlockMapping | Node::FlowMapping => {
                    push_mapping_children(frame.node, cur_entry, tables, &mut cursor, &mut stack);
                }
                Node::BlockMappingPair | Node::FlowPair => {
                    push_pair_children(frame.node, cur_entry, tables, &mut stack);
                }
                Node::BlockSequence | Node::FlowSequence => {
                    push_sequence_children(
                        frame.node,
                        cur_entry,
                        tables,
                        &mut cursor,
                        &mut builder,
                        &mut stack,
                    )?;
                }
                Node::BlockScalar
                | Node::SingleQuoteScalar
                | Node::DoubleQuoteScalar
                | Node::BooleanScalar
                | Node::FloatScalar
                | Node::IntegerScalar
                | Node::NullScalar
                | Node::StringScalar
                | Node::TimestampScalar
                | Node::Alias
                | Node::EscapeSequence
                | Node::AliasName
                | Node::Anchor
                | Node::AnchorName
                | Node::Tag
                | Node::YamlDirective
                | Node::YamlVersion
                | Node::TagDirective
                | Node::TagHandle
                | Node::TagPrefix
                | Node::ReservedDirective
                | Node::DirectiveName
                | Node::DirectiveParameter => {}
            }
        }

        Ok(Self {
            segment_buf: builder.segment_buf.into_boxed_str(),
            nodes: builder.nodes.into_boxed_slice(),
            by_node_id,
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

        let mut remaining = leaf.depth;
        let mut cursor = ParentPointer::Node(leaf_idx);
        while let ParentPointer::Node(node_idx) = cursor {
            let Some(next_remaining) = remaining.checked_sub(1_usize) else {
                return Err(PointerInvariantError);
            };
            remaining = next_remaining;
            let Some(pointer_node) = self.nodes.get(node_idx.0) else {
                return Err(PointerInvariantError);
            };
            segments.push(pointer_node.segment);
            cursor = pointer_node.parent;
        }
        if remaining != 0_usize {
            return Err(PointerInvariantError);
        }

        output.reserve(leaf.total_len);
        for seg in segments.iter().rev() {
            let Some(text) = self.segment_buf.get(seg.start..seg.end) else {
                return Err(PointerInvariantError);
            };
            output.push_str(text);
        }
        if output.len() != leaf.total_len {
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
        node: TsNode<'_>,
        inspect: impl FnOnce(&str) -> R,
    ) -> Result<PointerLookup<R>, PointerInvariantError> {
        let Some(&entry) = self.by_node_id.get(&node.id()) else {
            return Ok(PointerLookup::Absent);
        };
        let leaf_idx = match entry {
            PointerEntry::Root => return Ok(PointerLookup::Found(inspect(""))),
            PointerEntry::Unrepresentable => return Ok(PointerLookup::Unrepresentable),
            PointerEntry::Valid(idx) => idx,
        };
        let Some(&leaf) = self.nodes.get(leaf_idx.0) else {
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
