//! Lazy O(N + L) parent-linked canonical dotted `QualifiedName` path table builder for TOML trees.

use super::super::schemas;
use super::super::types::{
    AstNodeLookup, NodeDetail, NodeLink, TomlKeyPos, TomlNodeId, TomlText, TomlTextBuf,
    TomlTreeArena,
};
use super::path_table::{
    ArrayElemIdx, ParentPath, PathDepth, PathNode, PathNodeIdx, PathSegment, PathTable, SegmentId,
    SegmentRange,
};
use crate::domain::nodes::types::Node;
use rustc_hash::{FxBuildHasher, FxHashMap};

/// 64-bit FNV-1a hash of one interned canonical key segment.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct SegmentHash(u64);

/// Deduplicated trie edge key `(parent, segment)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TrieEdgeKey {
    /// Parent path slot.
    parent: ParentPath,
    /// Canonical edge segment.
    segment: PathSegment,
}

/// Linked-list pointer inside a hash bucket for collision-safe segment interning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BucketLink {
    /// End of collision chain.
    End,
    /// Next candidate segment id in the same hash bucket.
    Next(SegmentId),
}

/// Compute a fast deterministic 64-bit FNV-1a hash of one canonical key segment.
#[inline]
fn hash_segment(text: TomlText<'_>) -> SegmentHash {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &byte in text.0.as_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    SegmentHash(hash)
}

/// Outcome of interning one canonical segment string.
enum InternOutcome {
    /// Existing or newly allocated segment id.
    Interned(SegmentId),
    /// Segment table overflowed `u32::MAX`.
    Overflow,
}

/// Single-pass O(N + L) builder populating a parent-linked [`PathTable`].
struct PathBuilder {
    /// Contiguous UTF-8 buffer holding all distinct canonical key segments.
    segment_buf: TomlTextBuf,
    /// Reusable scratch buffer formatting one canonical key segment at a time.
    seg_scratch: TomlTextBuf,
    /// Byte ranges inside `segment_buf` indexed by `SegmentId`.
    segments: Vec<SegmentRange>,
    /// Collision-chain links parallel to `segments`.
    seg_next: Vec<BucketLink>,
    /// Hash bucket heads mapping 64-bit segment hash to first `SegmentId`.
    seg_buckets: FxHashMap<SegmentHash, SegmentId>,
    /// Deduplicated trie edges `(parent, segment) -> PathNodeIdx`.
    trie_children: FxHashMap<TrieEdgeKey, PathNodeIdx>,
    /// Next occurrence index per `[[array-table]]` header path slot.
    array_table_counts: FxHashMap<ParentPath, ArrayElemIdx>,
    /// Parent-linked canonical path nodes in creation order.
    nodes: Vec<PathNode>,
    /// Assigned path slot per `TomlNodeId`.
    slot_by_id: Vec<ParentPath>,
}

impl PathBuilder {
    /// Allocate a builder with all node slots initialized to `ParentPath::Root`.
    fn new(node_count: ArrayElemIdx) -> Self {
        Self {
            segment_buf: TomlTextBuf(String::new()),
            seg_scratch: TomlTextBuf(String::new()),
            segments: Vec::new(),
            seg_next: Vec::new(),
            seg_buckets: FxHashMap::with_hasher(FxBuildHasher),
            trie_children: FxHashMap::with_hasher(FxBuildHasher),
            array_table_counts: FxHashMap::with_hasher(FxBuildHasher),
            nodes: Vec::new(),
            slot_by_id: vec![ParentPath::Root; node_count.0],
        }
    }

    /// Return the next zero-based occurrence index for an `[[array-table]]` header path slot.
    fn next_array_table_index(&mut self, header: ParentPath) -> ArrayElemIdx {
        if let Some(entry) = self.array_table_counts.get_mut(&header) {
            let index = *entry;
            entry.0 = index.0.saturating_add(1_usize);
            return index;
        }
        let prev = self
            .array_table_counts
            .insert(header, ArrayElemIdx(1_usize));
        debug_assert!(prev.is_none(), "header checked absent before insert");
        ArrayElemIdx(0_usize)
    }

    /// Intern `self.seg_scratch` into `self.segment_buf` with exact collision checking.
    fn intern_segment_scratch(&mut self) -> InternOutcome {
        let candidate = self.seg_scratch.0.as_str();
        let hash = hash_segment(TomlText(candidate));
        let mut cursor = if let Some(&head) = self.seg_buckets.get(&hash) {
            BucketLink::Next(head)
        } else {
            BucketLink::End
        };
        while let BucketLink::Next(seg_id) = cursor {
            let idx = schemas::u32_to_usize(seg_id.0);
            if let Some(range) = self.segments.get(idx)
                && self.segment_buf.0.get(range.start.0..range.end.0) == Some(candidate)
            {
                return InternOutcome::Interned(seg_id);
            }
            let mut next_cursor = BucketLink::End;
            if let Some(&next) = self.seg_next.get(idx) {
                next_cursor = next;
            }
            cursor = next_cursor;
        }
        let Ok(new_id) = u32::try_from(self.segments.len()) else {
            return InternOutcome::Overflow;
        };
        let seg_id = SegmentId(new_id);
        let start = TomlKeyPos(self.segment_buf.0.len());
        self.segment_buf.0.push_str(candidate);
        let end = TomlKeyPos(self.segment_buf.0.len());
        self.segments.push(SegmentRange { start, end });
        let prev_head = if let Some(prev) = self.seg_buckets.insert(hash, seg_id) {
            BucketLink::Next(prev)
        } else {
            BucketLink::End
        };
        self.seg_next.push(prev_head);
        InternOutcome::Interned(seg_id)
    }

    /// Resolve or allocate the deduplicated child path node for `(parent, segment)`.
    fn child_path(&mut self, parent: ParentPath, segment: PathSegment) -> ParentPath {
        let edge_key = TrieEdgeKey { parent, segment };
        if let Some(&existing) = self.trie_children.get(&edge_key) {
            return ParentPath::Node(existing);
        }
        let parent_depth = match parent {
            ParentPath::Root => PathDepth(0_usize),
            ParentPath::Node(idx) => {
                if let Some(node) = self.nodes.get(schemas::u32_to_usize(idx.0)) {
                    node.depth
                } else {
                    PathDepth(0_usize)
                }
            }
        };
        let Ok(raw_idx) = u32::try_from(self.nodes.len()) else {
            return parent;
        };
        let node_idx = PathNodeIdx(raw_idx);
        self.nodes.push(PathNode {
            parent,
            segment,
            depth: PathDepth(parent_depth.0.saturating_add(1_usize)),
        });
        self.trie_children.extend([(edge_key, node_idx)]);
        ParentPath::Node(node_idx)
    }

    /// Format and intern one raw decoded key segment under `parent`.
    fn push_key_segment(&mut self, parent: ParentPath, raw_segment: TomlText<'_>) -> ParentPath {
        self.seg_scratch.0.clear();
        if self.seg_scratch.0.capacity() > 256_usize {
            self.seg_scratch.0.shrink_to(256_usize);
        }
        schemas::push_canonical_segment(raw_segment, &mut self.seg_scratch);
        match self.intern_segment_scratch() {
            InternOutcome::Interned(seg_id) => self.child_path(parent, PathSegment::Text(seg_id)),
            InternOutcome::Overflow => parent,
        }
    }

    /// Assign canonical path `slot` to `node_id`.
    fn assign(&mut self, node_id: TomlNodeId, slot: ParentPath) {
        if let Some(target) = self.slot_by_id.get_mut(schemas::u32_to_usize(node_id.0)) {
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
        let AstNodeLookup::Found(child) = schemas::node_at(arena, child_id) else {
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
        let AstNodeLookup::Found(pair) = schemas::node_at(arena, pair_id) else {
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
        let AstNodeLookup::Found(node) = schemas::node_at(arena, node_id) else {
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
                index: ArrayElemIdx(0_usize),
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
        index: ArrayElemIdx,
        stack: &mut Vec<PathWork>,
    ) {
        if let AstNodeLookup::Found(elem) = schemas::node_at(arena, elem_id)
            && let NodeLink::Node(next) = elem.next_sibling
        {
            stack.push(PathWork::ArrayElem {
                cursor: NodeLink::Node(next),
                array_slot,
                index: ArrayElemIdx(index.0.saturating_add(1_usize)),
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
            segment_buf: self.segment_buf,
            segments: self.segments.into_boxed_slice(),
            nodes: self.nodes.into_boxed_slice(),
            slot_by_id: self.slot_by_id.into_boxed_slice(),
        }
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
        index: ArrayElemIdx,
    },
}

/// Read the `first_child` link of `node_id` in `arena`.
#[inline]
fn first_child_of(arena: &TomlTreeArena, node_id: TomlNodeId) -> NodeLink {
    if let AstNodeLookup::Found(node) = schemas::node_at(arena, node_id) {
        node.first_child
    } else {
        NodeLink::Absent
    }
}

/// Build the complete canonical dotted `QualifiedName` table for `arena` in one linear O(N + L) pass.
pub(in super::super) fn collect_paths(arena: &TomlTreeArena) -> PathTable {
    let mut builder = PathBuilder::new(ArrayElemIdx(arena.nodes.len()));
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
                if let AstNodeLookup::Found(entry) = schemas::node_at(arena, entry_id) {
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
                let next_cursor = if let AstNodeLookup::Found(seg) = schemas::node_at(arena, seg_id)
                {
                    if let NodeDetail::String { decoded, .. } = seg.detail {
                        acc_slot = builder
                            .push_key_segment(acc_slot, schemas::decoded_str(arena, decoded));
                    }
                    builder.assign(seg_id, acc_slot);
                    seg.next_sibling
                } else {
                    NodeLink::Absent
                };
                stack.push(PathWork::KeySegments {
                    key_id,
                    seg_cursor: next_cursor,
                    acc_slot,
                    owner,
                });
            }
            PathWork::KeySegments {
                key_id,
                seg_cursor: NodeLink::Absent,
                acc_slot,
                owner,
            } => {
                builder.step_key_done(key_id, acc_slot, owner, &mut stack);
            }
            PathWork::Value { node_id, slot } => {
                builder.step_value(arena, node_id, slot, &mut stack)
            }
            PathWork::ArrayElem {
                cursor: NodeLink::Node(elem_id),
                array_slot,
                index,
            } => {
                builder.step_array_elem(arena, elem_id, array_slot, index, &mut stack);
            }
        }
    }
    builder.finish()
}
