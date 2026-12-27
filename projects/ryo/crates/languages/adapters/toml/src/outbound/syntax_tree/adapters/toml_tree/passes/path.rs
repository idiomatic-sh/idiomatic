//! Lazy O(N + L) parent-linked canonical dotted `QualifiedName` path table for TOML trees.

use super::super::schemas;
use super::super::types::{NodeDetail, NodeLink, TomlNodeId, TomlTreeArena};
use crate::domain::nodes::types::Node;
use core::cell::RefCell;
use core::fmt::Write as _;
use rustc_hash::{FxBuildHasher, FxHashMap};

/// Upper bound on scratch UTF-8 output buffer retained between path materializations.
const SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Upper bound on scratch segment-stack slots retained between path materializations.
const SCRATCH_RETAIN_SEGMENTS: usize = 128_usize;

/// Explicit internal invariant failure during TOML path materialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct PathInvariantError;

/// Closed outcome of looking up one TOML node's canonical dotted path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum PathLookup<T> {
    /// Node id is out of bounds for this arena.
    Absent,
    /// Exact canonical dotted path passed to the caller's inspection closure.
    Found(T),
}

/// Dense index into [`PathTable::segments`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct SegmentId(u32);

/// Dense index into [`PathTable::nodes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PathNodeIdx(u32);

/// Parent link in the O(N) parent-linked canonical TOML path trie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ParentPath {
    /// Document root / empty canonical path (`""`).
    Root,
    /// Child of an existing [`PathNode`].
    Node(PathNodeIdx),
}

/// Single canonical path step (either an interned key segment or an array/array-table index).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum PathSegment {
    /// Interned canonical key segment stored once in [`PathTable::segment_buf`].
    Text(SegmentId),
    /// Zero-based array element or `[[array-table]]` occurrence index.
    Index(usize),
}

/// Half-open UTF-8 byte range inside [`PathTable::segment_buf`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SegmentRange {
    /// Inclusive start byte offset in `segment_buf`.
    start: usize,
    /// Exclusive end byte offset in `segment_buf`.
    end: usize,
}

/// Linked-list pointer inside a hash bucket for collision-safe segment interning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BucketLink {
    /// End of collision chain.
    End,
    /// Next candidate segment id in the same hash bucket.
    Next(SegmentId),
}

/// One segment node in the parent-linked canonical TOML path trie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PathNode {
    /// Parent path node (or root).
    parent: ParentPath,
    /// Canonical segment added at this edge.
    segment: PathSegment,
    /// Segment depth from root (`1` for top-level keys).
    depth: usize,
}

/// Reusable scratch buffers for on-demand canonical path materialization without per-call allocation.
struct PathScratch {
    /// Bottom-up segments collected from leaf to root, formatted in reverse.
    segments: Vec<PathSegment>,
    /// Reused UTF-8 materialization buffer.
    output: String,
}

impl PathScratch {
    /// Construct an empty scratch buffer pair.
    const fn empty() -> Self {
        Self {
            segments: Vec::new(),
            output: String::new(),
        }
    }
}

/// Lazily constructed O(N + L) parent-linked canonical dotted path table indexed by `TomlNodeId`.
pub(in super::super) struct PathTable {
    /// Contiguous UTF-8 storage for all distinct canonical key segments.
    segment_buf: Box<str>,
    /// Byte ranges inside `segment_buf` indexed by `SegmentId`.
    segments: Box<[SegmentRange]>,
    /// Parent-linked canonical path trie nodes (`O(N)` nodes even for wide arrays or deep keys).
    nodes: Box<[PathNode]>,
    /// Canonical path slot per `TomlNodeId`.
    slot_by_id: Box<[ParentPath]>,
    /// Reusable per-file scratch buffers for on-demand `with_path` materialization.
    scratch: RefCell<PathScratch>,
}

/// Compute a fast deterministic 64-bit FNV-1a hash of one canonical key segment.
#[inline]
fn hash_segment(text: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &byte in text.as_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    hash
}

/// Single-pass O(N + L) builder populating a parent-linked [`PathTable`].
struct PathBuilder {
    /// Contiguous UTF-8 buffer holding all distinct canonical key segments.
    segment_buf: String,
    /// Reusable scratch buffer formatting one canonical key segment at a time.
    seg_scratch: String,
    /// Byte ranges inside `segment_buf` indexed by `SegmentId`.
    segments: Vec<SegmentRange>,
    /// Collision-chain links parallel to `segments`.
    seg_next: Vec<BucketLink>,
    /// Hash bucket heads mapping 64-bit segment hash to first `SegmentId`.
    seg_buckets: FxHashMap<u64, SegmentId>,
    /// Deduplicated trie edges `(parent, segment) -> PathNodeIdx`.
    trie_children: FxHashMap<(ParentPath, PathSegment), PathNodeIdx>,
    /// Parent-linked canonical path nodes in creation order.
    nodes: Vec<PathNode>,
    /// Assigned path slot per `TomlNodeId`.
    slot_by_id: Vec<ParentPath>,
}

impl PathBuilder {
    /// Allocate a builder with all node slots initialized to `ParentPath::Root`.
    fn new(node_count: usize) -> Self {
        Self {
            segment_buf: String::new(),
            seg_scratch: String::new(),
            segments: Vec::new(),
            seg_next: Vec::new(),
            seg_buckets: FxHashMap::with_hasher(FxBuildHasher),
            trie_children: FxHashMap::with_hasher(FxBuildHasher),
            nodes: Vec::new(),
            slot_by_id: vec![ParentPath::Root; node_count],
        }
    }

    /// Intern `self.seg_scratch` into `self.segment_buf` with exact collision checking.
    fn intern_segment_scratch(&mut self) -> Result<SegmentId, PathInvariantError> {
        let candidate = self.seg_scratch.as_str();
        let hash = hash_segment(candidate);
        let mut cursor = self
            .seg_buckets
            .get(&hash)
            .copied()
            .map_or(BucketLink::End, BucketLink::Next);
        while let BucketLink::Next(seg_id) = cursor {
            let idx = usize::try_from(seg_id.0).unwrap_or(usize::MAX);
            if let Some(range) = self.segments.get(idx)
                && self.segment_buf.get(range.start..range.end) == Some(candidate)
            {
                return Ok(seg_id);
            }
            cursor = self.seg_next.get(idx).copied().unwrap_or(BucketLink::End);
        }
        let Ok(new_id) = u32::try_from(self.segments.len()) else {
            return Err(PathInvariantError);
        };
        let seg_id = SegmentId(new_id);
        let start = self.segment_buf.len();
        self.segment_buf.push_str(candidate);
        let end = self.segment_buf.len();
        self.segments.push(SegmentRange { start, end });
        let prev_head = self
            .seg_buckets
            .insert(hash, seg_id)
            .map_or(BucketLink::End, BucketLink::Next);
        self.seg_next.push(prev_head);
        Ok(seg_id)
    }

    /// Resolve or allocate the deduplicated child path node for `(parent, segment)`.
    fn child_path(&mut self, parent: ParentPath, segment: PathSegment) -> ParentPath {
        if let Some(&existing) = self.trie_children.get(&(parent, segment)) {
            return ParentPath::Node(existing);
        }
        let parent_depth = match parent {
            ParentPath::Root => 0_usize,
            ParentPath::Node(idx) => self
                .nodes
                .get(usize::try_from(idx.0).unwrap_or(usize::MAX))
                .map_or(0_usize, |node| node.depth),
        };
        let Ok(raw_idx) = u32::try_from(self.nodes.len()) else {
            return parent;
        };
        let node_idx = PathNodeIdx(raw_idx);
        self.nodes.push(PathNode {
            parent,
            segment,
            depth: parent_depth.saturating_add(1_usize),
        });
        self.trie_children.extend([((parent, segment), node_idx)]);
        ParentPath::Node(node_idx)
    }

    /// Format and intern one raw decoded key segment under `parent`.
    fn push_key_segment(&mut self, parent: ParentPath, raw_segment: &str) -> ParentPath {
        self.seg_scratch.clear();
        self.seg_scratch.shrink_to(256_usize);
        schemas::push_canonical_segment(raw_segment, &mut self.seg_scratch);
        match self.intern_segment_scratch() {
            Ok(seg_id) => self.child_path(parent, PathSegment::Text(seg_id)),
            Err(PathInvariantError) => parent,
        }
    }

    /// Attach a zero-based array or `[[array-table]]` index under `parent`.
    fn push_index_segment(&mut self, parent: ParentPath, index: usize) -> ParentPath {
        self.child_path(parent, PathSegment::Index(index))
    }

    /// Assign canonical path `slot` to `node_id`.
    fn assign(&mut self, node_id: TomlNodeId, slot: ParentPath) {
        if let Some(target) = self
            .slot_by_id
            .get_mut(usize::try_from(node_id.0).unwrap_or(usize::MAX))
        {
            *target = slot;
        }
    }

    /// Freeze this builder into an immutable O(N + L) [`PathTable`].
    fn finish(self) -> PathTable {
        PathTable {
            segment_buf: self.segment_buf.into_boxed_str(),
            segments: self.segments.into_boxed_slice(),
            nodes: self.nodes.into_boxed_slice(),
            slot_by_id: self.slot_by_id.into_boxed_slice(),
            scratch: RefCell::new(PathScratch::empty()),
        }
    }
}

impl PathTable {
    /// Materialize the canonical dotted path for `node` into reusable scratch and pass it to `inspect`.
    #[inline]
    pub(in super::super) fn with_path<R>(
        &self,
        node: TomlNodeId,
        inspect: impl FnOnce(&str) -> R,
    ) -> Result<PathLookup<R>, PathInvariantError> {
        let idx = usize::try_from(node.0).unwrap_or(usize::MAX);
        let Some(&slot) = self.slot_by_id.get(idx) else {
            return Ok(PathLookup::Absent);
        };
        let leaf_idx = match slot {
            ParentPath::Root => return Ok(PathLookup::Found(inspect(""))),
            ParentPath::Node(node_idx) => node_idx,
        };
        let Some(leaf) = self
            .nodes
            .get(usize::try_from(leaf_idx.0).unwrap_or(usize::MAX))
        else {
            return Err(PathInvariantError);
        };
        let Ok(mut scratch_guard) = self.scratch.try_borrow_mut() else {
            return Err(PathInvariantError);
        };
        let PathScratch { segments, output } = &mut *scratch_guard;
        segments.clear();
        output.clear();

        let mut remaining = leaf.depth;
        let mut cursor = ParentPath::Node(leaf_idx);
        while let ParentPath::Node(node_idx) = cursor {
            let Some(next_remaining) = remaining.checked_sub(1_usize) else {
                return Err(PathInvariantError);
            };
            remaining = next_remaining;
            let Some(path_node) = self
                .nodes
                .get(usize::try_from(node_idx.0).unwrap_or(usize::MAX))
            else {
                return Err(PathInvariantError);
            };
            segments.push(path_node.segment);
            cursor = path_node.parent;
        }
        if remaining != 0_usize {
            return Err(PathInvariantError);
        }

        for (step, &seg) in segments.iter().rev().enumerate() {
            if step > 0_usize {
                output.push('.');
            }
            match seg {
                PathSegment::Text(seg_id) => {
                    let seg_pos = usize::try_from(seg_id.0).unwrap_or(usize::MAX);
                    let Some(range) = self.segments.get(seg_pos) else {
                        return Err(PathInvariantError);
                    };
                    let Some(text) = self.segment_buf.get(range.start..range.end) else {
                        return Err(PathInvariantError);
                    };
                    output.push_str(text);
                }
                PathSegment::Index(index) => {
                    if write!(output, "{index}").is_err() {
                        return Err(PathInvariantError);
                    }
                }
            }
        }
        let result = inspect(output.as_str());
        if output.capacity() > SCRATCH_RETAIN_BYTES {
            output.clear();
            output.shrink_to(SCRATCH_RETAIN_BYTES);
        }
        if segments.capacity() > SCRATCH_RETAIN_SEGMENTS {
            segments.clear();
            segments.shrink_to(SCRATCH_RETAIN_SEGMENTS);
        }
        Ok(PathLookup::Found(result))
    }

    /// Return `(node_count, interned_segment_bytes)` for asymptotic memory tests.
    #[cfg(test)]
    pub(in super::super) const fn stats(&self) -> (usize, usize) {
        (self.nodes.len(), self.segment_buf.len())
    }
}

/// Assign canonical dotted paths to `key_id` and every `KeySegment` under it, returning the full slot.
fn assign_key_paths(
    arena: &TomlTreeArena,
    key_id: TomlNodeId,
    base_slot: ParentPath,
    builder: &mut PathBuilder,
) -> ParentPath {
    let Some(key_node) = arena
        .nodes
        .get(usize::try_from(key_id.0).unwrap_or(0_usize))
    else {
        return base_slot;
    };
    let mut last_slot = base_slot;
    let mut cursor = key_node.first_child;
    while let NodeLink::Node(seg_id) = cursor {
        let Some(seg) = arena
            .nodes
            .get(usize::try_from(seg_id.0).unwrap_or(0_usize))
        else {
            break;
        };
        if let NodeDetail::String { decoded, .. } = seg.detail {
            let text = schemas::decoded_str(arena, decoded);
            last_slot = builder.push_key_segment(last_slot, text);
        }
        builder.assign(seg_id, last_slot);
        cursor = seg.next_sibling;
    }
    builder.assign(key_id, last_slot);
    last_slot
}

/// Push pair children of an inline table onto `stack` and assign their canonical path slots.
fn push_inline_table_paths(
    arena: &TomlTreeArena,
    first_child: NodeLink,
    table_slot: ParentPath,
    builder: &mut PathBuilder,
    stack: &mut Vec<(TomlNodeId, ParentPath)>,
) {
    let mut cursor = first_child;
    while let NodeLink::Node(pair_id) = cursor {
        let Some(pair) = arena
            .nodes
            .get(usize::try_from(pair_id.0).unwrap_or(0_usize))
        else {
            break;
        };
        let pair_slot = match pair.key_child {
            NodeLink::Node(key_id) => assign_key_paths(arena, key_id, table_slot, builder),
            NodeLink::Absent => table_slot,
        };
        builder.assign(pair_id, pair_slot);
        if let NodeLink::Node(child_val) = pair.value_child {
            stack.push((child_val, pair_slot));
        }
        cursor = pair.next_sibling;
    }
}

/// Push element children of an array onto `stack` with indexed canonical path slots.
fn push_array_paths(
    arena: &TomlTreeArena,
    first_child: NodeLink,
    array_slot: ParentPath,
    builder: &mut PathBuilder,
    stack: &mut Vec<(TomlNodeId, ParentPath)>,
) {
    let mut cursor = first_child;
    let mut elem_index = 0_usize;
    while let NodeLink::Node(elem_id) = cursor {
        let elem_slot = builder.push_index_segment(array_slot, elem_index);
        stack.push((elem_id, elem_slot));
        elem_index = elem_index.saturating_add(1_usize);
        cursor = arena
            .nodes
            .get(usize::try_from(elem_id.0).unwrap_or(0_usize))
            .map_or(NodeLink::Absent, |child| child.next_sibling);
    }
}

/// Assign canonical dotted paths to a value subtree (`Pair` value or `Array` element).
fn assign_value_paths(
    arena: &TomlTreeArena,
    value_id: TomlNodeId,
    path_slot: ParentPath,
    builder: &mut PathBuilder,
) {
    let mut stack: Vec<(TomlNodeId, ParentPath)> = vec![(value_id, path_slot)];
    while let Some((node_id, current_slot)) = stack.pop() {
        let Some(node) = arena
            .nodes
            .get(usize::try_from(node_id.0).unwrap_or(0_usize))
        else {
            continue;
        };
        builder.assign(node_id, current_slot);
        match node.kind {
            Node::InlineTable => {
                push_inline_table_paths(arena, node.first_child, current_slot, builder, &mut stack);
            }
            Node::Array => {
                push_array_paths(arena, node.first_child, current_slot, builder, &mut stack);
            }
            Node::Document
            | Node::Table
            | Node::ArrayTable
            | Node::Pair
            | Node::Key
            | Node::KeySegment
            | Node::String
            | Node::Integer
            | Node::Float
            | Node::Boolean
            | Node::Datetime => {}
        }
    }
}

/// Build the complete canonical dotted `QualifiedName` table for `arena` in one linear O(N + L) pass.
pub(in super::super) fn collect_paths(arena: &TomlTreeArena) -> PathTable {
    let mut builder = PathBuilder::new(arena.nodes.len());
    let Some(root) = arena.nodes.first() else {
        return builder.finish();
    };
    let mut array_table_counts: FxHashMap<ParentPath, usize> =
        FxHashMap::with_hasher(FxBuildHasher);
    let mut cursor = root.first_child;
    while let NodeLink::Node(child_id) = cursor {
        let Some(child) = arena
            .nodes
            .get(usize::try_from(child_id.0).unwrap_or(0_usize))
        else {
            break;
        };
        match child.kind {
            Node::Pair => {
                let pair_slot = match child.key_child {
                    NodeLink::Node(key_id) => {
                        assign_key_paths(arena, key_id, ParentPath::Root, &mut builder)
                    }
                    NodeLink::Absent => ParentPath::Root,
                };
                builder.assign(child_id, pair_slot);
                if let NodeLink::Node(val_id) = child.value_child {
                    assign_value_paths(arena, val_id, pair_slot, &mut builder);
                }
            }
            Node::Table => {
                let table_slot = match child.key_child {
                    NodeLink::Node(key_id) => {
                        assign_key_paths(arena, key_id, ParentPath::Root, &mut builder)
                    }
                    NodeLink::Absent => ParentPath::Root,
                };
                builder.assign(child_id, table_slot);
                assign_table_entries(arena, child.first_child, table_slot, &mut builder);
            }
            Node::ArrayTable => {
                let raw_slot = match child.key_child {
                    NodeLink::Node(key_id) => {
                        assign_key_paths(arena, key_id, ParentPath::Root, &mut builder)
                    }
                    NodeLink::Absent => ParentPath::Root,
                };
                let index = next_array_table_index(&mut array_table_counts, raw_slot);
                let indexed_slot = builder.push_index_segment(raw_slot, index);
                builder.assign(child_id, indexed_slot);
                assign_table_entries(arena, child.first_child, indexed_slot, &mut builder);
            }
            Node::Document
            | Node::Key
            | Node::KeySegment
            | Node::Array
            | Node::InlineTable
            | Node::String
            | Node::Integer
            | Node::Float
            | Node::Boolean
            | Node::Datetime => {}
        }
        cursor = child.next_sibling;
    }
    builder.finish()
}

/// Return the next zero-based occurrence index for an `[[array-table]]` header path slot.
fn next_array_table_index(counts: &mut FxHashMap<ParentPath, usize>, header: ParentPath) -> usize {
    if let Some(entry) = counts.get_mut(&header) {
        let index = *entry;
        *entry = index.saturating_add(1_usize);
        return index;
    }
    let prev = counts.insert(header, 1_usize);
    debug_assert!(prev.is_none(), "header checked absent before insert");
    0_usize
}

/// Assign canonical dotted paths to every `Pair` entry inside a `[table]` or `[[array-table]]`.
fn assign_table_entries(
    arena: &TomlTreeArena,
    first_child: NodeLink,
    table_slot: ParentPath,
    builder: &mut PathBuilder,
) {
    let mut cursor = first_child;
    while let NodeLink::Node(entry_id) = cursor {
        let Some(entry) = arena
            .nodes
            .get(usize::try_from(entry_id.0).unwrap_or(0_usize))
        else {
            break;
        };
        if entry.kind == Node::Pair {
            let pair_slot = match entry.key_child {
                NodeLink::Node(key_id) => assign_key_paths(arena, key_id, table_slot, builder),
                NodeLink::Absent => table_slot,
            };
            builder.assign(entry_id, pair_slot);
            if let NodeLink::Node(val_id) = entry.value_child {
                assign_value_paths(arena, val_id, pair_slot, builder);
            }
        }
        cursor = entry.next_sibling;
    }
}
