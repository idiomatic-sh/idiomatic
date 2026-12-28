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
    /// Next occurrence index per `[[array-table]]` header path slot.
    array_table_counts: FxHashMap<ParentPath, usize>,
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
            array_table_counts: FxHashMap::with_hasher(FxBuildHasher),
            nodes: Vec::new(),
            slot_by_id: vec![ParentPath::Root; node_count],
        }
    }

    /// Return the next zero-based occurrence index for an `[[array-table]]` header path slot.
    fn next_array_table_index(&mut self, header: ParentPath) -> usize {
        if let Some(entry) = self.array_table_counts.get_mut(&header) {
            let index = *entry;
            *entry = index.saturating_add(1_usize);
            return index;
        }
        let prev = self.array_table_counts.insert(header, 1_usize);
        debug_assert!(prev.is_none(), "header checked absent before insert");
        0_usize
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
            let mut next_cursor = BucketLink::End;
            if let Some(&next) = self.seg_next.get(idx) {
                next_cursor = next;
            }
            cursor = next_cursor;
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

    /// Assign canonical path `slot` to `node_id`.
    fn assign(&mut self, node_id: TomlNodeId, slot: ParentPath) {
        if let Some(target) = self
            .slot_by_id
            .get_mut(usize::try_from(node_id.0).unwrap_or(usize::MAX))
        {
            *target = slot;
        }
    }

    /// Lower one top-level document child onto `stack`.
    fn step_doc_child(
        &mut self,
        arena: &TomlTreeArena,
        child_id: TomlNodeId,
        stack: &mut Vec<PathWork>,
    ) {
        let Some(child) = arena
            .nodes
            .get(usize::try_from(child_id.0).unwrap_or(0_usize))
        else {
            return;
        };
        if let NodeLink::Node(next) = child.next_sibling {
            stack.push(PathWork::DocChild(NodeLink::Node(next)));
        }
        match child.kind {
            Node::Pair => stack.push(PathWork::Pair {
                pair_id: child_id,
                base_slot: ParentPath::Root,
            }),
            Node::Table => match child.key_child {
                NodeLink::Node(key_id) => stack.push(PathWork::KeySegments {
                    key_id,
                    seg_cursor: first_child_of(arena, key_id),
                    acc_slot: ParentPath::Root,
                    owner: KeyOwner::Table {
                        table_id: child_id,
                        first_child: child.first_child,
                    },
                }),
                NodeLink::Absent => {
                    self.assign(child_id, ParentPath::Root);
                    stack.push(PathWork::PairList {
                        cursor: child.first_child,
                        slot: ParentPath::Root,
                    });
                }
            },
            Node::ArrayTable => match child.key_child {
                NodeLink::Node(key_id) => stack.push(PathWork::KeySegments {
                    key_id,
                    seg_cursor: first_child_of(arena, key_id),
                    acc_slot: ParentPath::Root,
                    owner: KeyOwner::ArrayTable {
                        table_id: child_id,
                        first_child: child.first_child,
                    },
                }),
                NodeLink::Absent => {
                    let index = self.next_array_table_index(ParentPath::Root);
                    let indexed = self.child_path(ParentPath::Root, PathSegment::Index(index));
                    self.assign(child_id, indexed);
                    stack.push(PathWork::PairList {
                        cursor: child.first_child,
                        slot: indexed,
                    });
                }
            },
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
    }

    /// Lower one `Pair` node under `base_slot` onto `stack`.
    fn step_pair(
        &mut self,
        arena: &TomlTreeArena,
        pair_id: TomlNodeId,
        base_slot: ParentPath,
        stack: &mut Vec<PathWork>,
    ) {
        let Some(pair) = arena
            .nodes
            .get(usize::try_from(pair_id.0).unwrap_or(0_usize))
        else {
            return;
        };
        match pair.key_child {
            NodeLink::Node(key_id) => stack.push(PathWork::KeySegments {
                key_id,
                seg_cursor: first_child_of(arena, key_id),
                acc_slot: base_slot,
                owner: KeyOwner::Pair {
                    pair_id,
                    value_child: pair.value_child,
                },
            }),
            NodeLink::Absent => {
                self.assign(pair_id, base_slot);
                if let NodeLink::Node(val_id) = pair.value_child {
                    stack.push(PathWork::Value {
                        node_id: val_id,
                        slot: base_slot,
                    });
                }
            }
        }
    }

    /// Finalize a completed `Key` node and enqueue its owner's value or table entries onto `stack`.
    fn step_key_done(
        &mut self,
        key_id: TomlNodeId,
        acc_slot: ParentPath,
        owner: KeyOwner,
        stack: &mut Vec<PathWork>,
    ) {
        self.assign(key_id, acc_slot);
        match owner {
            KeyOwner::Pair {
                pair_id,
                value_child,
            } => {
                self.assign(pair_id, acc_slot);
                if let NodeLink::Node(val_id) = value_child {
                    stack.push(PathWork::Value {
                        node_id: val_id,
                        slot: acc_slot,
                    });
                }
            }
            KeyOwner::Table {
                table_id,
                first_child,
            } => {
                self.assign(table_id, acc_slot);
                stack.push(PathWork::PairList {
                    cursor: first_child,
                    slot: acc_slot,
                });
            }
            KeyOwner::ArrayTable {
                table_id,
                first_child,
            } => {
                let index = self.next_array_table_index(acc_slot);
                let indexed = self.child_path(acc_slot, PathSegment::Index(index));
                self.assign(table_id, indexed);
                stack.push(PathWork::PairList {
                    cursor: first_child,
                    slot: indexed,
                });
            }
        }
    }

    /// Assign `slot` to a value node and schedule any inline-table or array children onto `stack`.
    fn step_value(
        &mut self,
        arena: &TomlTreeArena,
        node_id: TomlNodeId,
        slot: ParentPath,
        stack: &mut Vec<PathWork>,
    ) {
        let Some(node) = arena
            .nodes
            .get(usize::try_from(node_id.0).unwrap_or(0_usize))
        else {
            return;
        };
        self.assign(node_id, slot);
        match node.kind {
            Node::InlineTable => stack.push(PathWork::PairList {
                cursor: node.first_child,
                slot,
            }),
            Node::Array => stack.push(PathWork::ArrayElem {
                cursor: node.first_child,
                array_slot: slot,
                index: 0_usize,
            }),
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

    /// Assign `slot` to one array element and enqueue its next sibling and value subtree onto `stack`.
    fn step_array_elem(
        &mut self,
        arena: &TomlTreeArena,
        elem_id: TomlNodeId,
        array_slot: ParentPath,
        index: usize,
        stack: &mut Vec<PathWork>,
    ) {
        if let Some(elem) = arena
            .nodes
            .get(usize::try_from(elem_id.0).unwrap_or(0_usize))
            && let NodeLink::Node(next) = elem.next_sibling
        {
            stack.push(PathWork::ArrayElem {
                cursor: NodeLink::Node(next),
                array_slot,
                index: index.saturating_add(1_usize),
            });
        }
        let elem_slot = self.child_path(array_slot, PathSegment::Index(index));
        stack.push(PathWork::Value {
            node_id: elem_id,
            slot: elem_slot,
        });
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

/// Owner continuation executed after all `KeySegment`s of a `Key` node are resolved.
#[derive(Clone, Copy)]
enum KeyOwner {
    /// Key belongs to a `Pair` whose optional value subtree inherits the resolved path.
    Pair {
        /// Owning `Pair` node id.
        pair_id: TomlNodeId,
        /// Optional value child of the pair.
        value_child: NodeLink,
    },
    /// Key belongs to a standard `[table]` whose entries inherit the resolved path.
    Table {
        /// Owning `Table` node id.
        table_id: TomlNodeId,
        /// First child of the table.
        first_child: NodeLink,
    },
    /// Key belongs to an `[[array-table]]` whose entries inherit the indexed path.
    ArrayTable {
        /// Owning `ArrayTable` node id.
        table_id: TomlNodeId,
        /// First child of the array-table.
        first_child: NodeLink,
    },
}

/// Unified explicit worklist item for single-pass O(N + L) TOML path assignment.
enum PathWork {
    /// Walk document-level sibling chain (`Pair`, `Table`, `ArrayTable`).
    DocChild(NodeLink),
    /// Walk `Pair` entries inside a `[table]`, `[[array-table]]`, or `InlineTable`.
    PairList {
        /// Next entry sibling.
        cursor: NodeLink,
        /// Canonical path of the enclosing table.
        slot: ParentPath,
    },
    /// Assign canonical path slot to a `Pair` node and enqueue its key segments and value.
    Pair {
        /// Owning `Pair` node id.
        pair_id: TomlNodeId,
        /// Enclosing table or root canonical path.
        base_slot: ParentPath,
    },
    /// Walk `KeySegment` siblings of a `Key`, then finish `owner`.
    KeySegments {
        /// Owning `Key` node id.
        key_id: TomlNodeId,
        /// Next `KeySegment` sibling.
        seg_cursor: NodeLink,
        /// Accumulated canonical path slot so far.
        acc_slot: ParentPath,
        /// Owner continuation once all key segments finish.
        owner: KeyOwner,
    },
    /// Assign canonical path slot to a value subtree (`InlineTable`, `Array`, or scalar).
    Value {
        /// Value AST node id.
        node_id: TomlNodeId,
        /// Canonical path slot assigned to this value.
        slot: ParentPath,
    },
    /// Walk element siblings inside an `Array`.
    ArrayElem {
        /// Next array element sibling.
        cursor: NodeLink,
        /// Canonical path of the enclosing array.
        array_slot: ParentPath,
        /// Zero-based index of the current element.
        index: usize,
    },
}

/// Read the `first_child` link of `node_id` in `arena`.
#[inline]
fn first_child_of(arena: &TomlTreeArena, node_id: TomlNodeId) -> NodeLink {
    arena
        .nodes
        .get(usize::try_from(node_id.0).unwrap_or(0_usize))
        .map_or(NodeLink::Absent, |node| node.first_child)
}

/// Build the complete canonical dotted `QualifiedName` table for `arena` in one linear O(N + L) pass.
pub(in super::super) fn collect_paths(arena: &TomlTreeArena) -> PathTable {
    let mut builder = PathBuilder::new(arena.nodes.len());
    let Some(root) = arena.nodes.first() else {
        return builder.finish();
    };
    let mut stack: Vec<PathWork> = Vec::with_capacity(32_usize);
    stack.push(PathWork::DocChild(root.first_child));
    while let Some(work) = stack.pop() {
        match work {
            PathWork::DocChild(NodeLink::Absent)
            | PathWork::PairList {
                cursor: NodeLink::Absent,
                ..
            }
            | PathWork::ArrayElem {
                cursor: NodeLink::Absent,
                ..
            } => {}
            PathWork::DocChild(NodeLink::Node(child_id)) => {
                builder.step_doc_child(arena, child_id, &mut stack);
            }
            PathWork::PairList {
                cursor: NodeLink::Node(entry_id),
                slot,
            } => {
                if let Some(entry) = arena
                    .nodes
                    .get(usize::try_from(entry_id.0).unwrap_or(0_usize))
                {
                    if let NodeLink::Node(next) = entry.next_sibling {
                        stack.push(PathWork::PairList {
                            cursor: NodeLink::Node(next),
                            slot,
                        });
                    }
                    if entry.kind == Node::Pair {
                        stack.push(PathWork::Pair {
                            pair_id: entry_id,
                            base_slot: slot,
                        });
                    }
                }
            }
            PathWork::Pair { pair_id, base_slot } => {
                builder.step_pair(arena, pair_id, base_slot, &mut stack);
            }
            PathWork::KeySegments {
                key_id,
                seg_cursor: NodeLink::Node(seg_id),
                mut acc_slot,
                owner,
            } => {
                let Some(seg) = arena
                    .nodes
                    .get(usize::try_from(seg_id.0).unwrap_or(0_usize))
                else {
                    stack.push(PathWork::KeySegments {
                        key_id,
                        seg_cursor: NodeLink::Absent,
                        acc_slot,
                        owner,
                    });
                    continue;
                };
                if let NodeDetail::String { decoded, .. } = seg.detail {
                    acc_slot =
                        builder.push_key_segment(acc_slot, schemas::decoded_str(arena, decoded));
                }
                builder.assign(seg_id, acc_slot);
                stack.push(PathWork::KeySegments {
                    key_id,
                    seg_cursor: seg.next_sibling,
                    acc_slot,
                    owner,
                });
            }
            PathWork::KeySegments {
                key_id,
                seg_cursor: NodeLink::Absent,
                acc_slot,
                owner,
            } => builder.step_key_done(key_id, acc_slot, owner, &mut stack),
            PathWork::Value { node_id, slot } => {
                builder.step_value(arena, node_id, slot, &mut stack);
            }
            PathWork::ArrayElem {
                cursor: NodeLink::Node(elem_id),
                array_slot,
                index,
            } => builder.step_array_elem(arena, elem_id, array_slot, index, &mut stack),
        }
    }
    builder.finish()
}
