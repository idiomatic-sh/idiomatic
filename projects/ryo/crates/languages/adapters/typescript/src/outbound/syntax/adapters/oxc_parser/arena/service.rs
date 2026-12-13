//! Low-level flat-arena operations: handle decoding, intrusive child/property lists, and pooled text slicing.

mod visitor;

use super::super::constants::{
    ALLOCATOR_RETAIN_BYTES, ARENA_RETAIN_ITEMS, ARENA_RETAIN_TEXT_BYTES, LEAF_TAG, NO_INDEX,
};
use super::super::types::{
    ArenaCapacity, ChildRange, ChildSpan, CollectDecoded, DecodedIndex, FlatArena, FlatLeaf,
    FlatNode, FlatProp, LeafIndex, LiteralMatch, NodeIndex, OxcDecoded, OxcWalkScratch,
    PieceHandle, PieceRef, PropIndex, PropValue, RawLeaf, ScratchHandles, SemanticNodeIndex,
    TextPool, TextRange, TrackNodes, VisitorStack, WrittenNodePosition,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::{LOWERED_FLAG, RAISED_FLAG, TYPESCRIPT_SYNTAX_FLAG};
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::types::SiblingHandle;
use oxc_allocator::Allocator;
use oxc_ast_visit::Visit as _;
use oxc_parser::ParserReturn;
use oxc_span::Span;
use ryo_language::{Count, NameText, Offset, Position, PropertyId};

/// Project the Oxc tree using the instruments selected by the provider.
#[derive(Clone, Debug)]
pub(crate) struct ArenaService<I> {
    /// Records this pass on the linked kit.
    instruments: I,
}

impl<I> ArenaService<I>
where
    I: ryo_language::Instruments,
{
    /// Bind the pass once at the provider root.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Converts an AST `NodeIndex` into a `PieceHandle`.
const fn node_handle(index: NodeIndex) -> PieceHandle {
    PieceHandle(index.0)
}

/// Converts a `LeafIndex` into a tagged `PieceHandle`.
const fn leaf_handle(index: LeafIndex) -> PieceHandle {
    PieceHandle(index.0 | LEAF_TAG)
}

/// Decodes a `PieceHandle` into a `PieceRef`, returning `None` for `NO_INDEX`.
const fn piece_ref(handle: PieceHandle) -> Option<PieceRef> {
    if handle.0 == NO_INDEX {
        None
    } else if (handle.0 & LEAF_TAG) != 0_u32 {
        Some(PieceRef::Leaf(LeafIndex(handle.0 & !LEAF_TAG)))
    } else {
        Some(PieceRef::Node(NodeIndex(handle.0)))
    }
}

/// Borrows the `FlatNode` at `index`.
fn node_at(arena: &FlatArena, index: NodeIndex) -> Option<&FlatNode> {
    arena
        .nodes
        .get(usize::try_from(index.0).unwrap_or(usize::MAX))
}

/// Mutably borrows the `FlatNode` at `index`.
fn node_at_mut(arena: &mut FlatArena, index: NodeIndex) -> Option<&mut FlatNode> {
    arena
        .nodes
        .get_mut(usize::try_from(index.0).unwrap_or(usize::MAX))
}

/// Borrows the `FlatLeaf` at `index`.
fn leaf_at(arena: &FlatArena, index: LeafIndex) -> Option<&FlatLeaf> {
    arena
        .leaves
        .get(usize::try_from(index.0).unwrap_or(usize::MAX))
}

/// Mutably borrows the `FlatLeaf` at `index`.
fn leaf_at_mut(arena: &mut FlatArena, index: LeafIndex) -> Option<&mut FlatLeaf> {
    arena
        .leaves
        .get_mut(usize::try_from(index.0).unwrap_or(usize::MAX))
}

/// Returns the next sibling of `handle` in `arena`.
fn next_sibling(arena: &FlatArena, handle: PieceHandle) -> PieceHandle {
    match piece_ref(handle) {
        Some(PieceRef::Leaf(index)) => {
            leaf_at(arena, index).map_or(PieceHandle(NO_INDEX), |leaf| leaf.next_sibling)
        }
        Some(PieceRef::Node(index)) => {
            node_at(arena, index).map_or(PieceHandle(NO_INDEX), |node| node.next_sibling)
        }
        None => PieceHandle(NO_INDEX),
    }
}

/// Updates the next-sibling link of `handle` in `arena`.
fn set_next_sibling(arena: &mut FlatArena, handle: PieceHandle, next: PieceHandle) {
    match piece_ref(handle) {
        Some(PieceRef::Leaf(index)) => {
            if let Some(leaf) = leaf_at_mut(arena, index) {
                leaf.next_sibling = next;
            }
        }
        Some(PieceRef::Node(index)) => {
            if let Some(node) = node_at_mut(arena, index) {
                node.next_sibling = next;
            }
        }
        None => {
            // Absent handle has no sibling link to update.
        }
    }
}

/// Returns the source `Span` of `handle`.
fn span_of(arena: &FlatArena, handle: PieceHandle) -> Span {
    match piece_ref(handle) {
        Some(PieceRef::Leaf(index)) => {
            leaf_at(arena, index).map_or(Span::new(0_u32, 0_u32), |leaf| leaf.span)
        }
        Some(PieceRef::Node(index)) => {
            node_at(arena, index).map_or(Span::new(0_u32, 0_u32), |node| node.span)
        }
        None => Span::new(0_u32, 0_u32),
    }
}

/// Copies `text` into `arena.text_pool` and returns its `TextRange`.
fn intern_text(arena: &mut FlatArena, text: NameText<'_>) -> TextRange {
    let start = u32::try_from(arena.text_pool.0.len()).unwrap_or(u32::MAX);
    arena.text_pool.0.push_str(<&str>::from(text));
    let end = u32::try_from(arena.text_pool.0.len()).unwrap_or(u32::MAX);
    TextRange(Span::new(start, end))
}

/// Copies `text` into `arena.text_pool`, records its `TextRange` in `arena.decoded_ranges`, and returns its `DecodedIndex`.
fn push_decoded(arena: &mut FlatArena, text: NameText<'_>) -> DecodedIndex {
    let range = intern_text(arena, text);
    let idx = DecodedIndex(u32::try_from(arena.decoded_ranges.len()).unwrap_or(NO_INDEX));
    arena.decoded_ranges.push(range);
    idx
}

/// Prepends one `FlatProp` to a node's property list and returns the new `PropIndex` head.
fn push_prop(
    arena: &mut FlatArena,
    head: PropIndex,
    id: PropertyId,
    value: PropValue,
) -> PropIndex {
    let idx = PropIndex(u32::try_from(arena.properties.len()).unwrap_or(NO_INDEX));
    arena.properties.push(FlatProp {
        id,
        value,
        next: head,
    });
    idx
}

/// Allocates a `FlatNode` in `arena`, recording its semantic `node_id` when `track_nodes == TrackNodes::Yes`.
fn alloc_node(
    arena: &mut FlatArena,
    track_nodes: TrackNodes,
    kind: Kind,
    span: Span,
    first_prop: PropIndex,
    node_id: SemanticNodeIndex,
) -> NodeIndex {
    let index = NodeIndex(u32::try_from(arena.nodes.len()).unwrap_or(NO_INDEX));
    arena.nodes.push(FlatNode {
        kind,
        span,
        first_child: PieceHandle(NO_INDEX),
        last_child: PieceHandle(NO_INDEX),
        next_sibling: PieceHandle(NO_INDEX),
        first_prop,
    });
    if track_nodes == TrackNodes::Yes {
        arena.node_ids.push(node_id);
    }
    index
}

/// Appends a `RawLeaf` to `arena.leaves` and returns its `LeafIndex`.
fn alloc_leaf(arena: &mut FlatArena, raw: RawLeaf) -> LeafIndex {
    let index = LeafIndex(u32::try_from(arena.leaves.len()).unwrap_or(NO_INDEX));
    arena.leaves.push(FlatLeaf {
        kind: raw.kind,
        span: raw.span,
        decoded: raw.decoded,
        next_sibling: PieceHandle(NO_INDEX),
    });
    index
}

/// Appends a single detached `child` handle to `parent`'s child list.
fn append_child(arena: &mut FlatArena, parent: NodeIndex, child: PieceHandle) {
    set_next_sibling(arena, child, PieceHandle(NO_INDEX));
    let previous_last =
        node_at(arena, parent).map_or(PieceHandle(NO_INDEX), |node| node.last_child);
    if previous_last.0 == NO_INDEX {
        if let Some(node) = node_at_mut(arena, parent) {
            node.first_child = child;
            node.last_child = child;
        }
    } else {
        set_next_sibling(arena, previous_last, child);
        if let Some(node) = node_at_mut(arena, parent) {
            node.last_child = child;
        }
    }
}

/// Splices a non-empty or empty linked list `range` onto the end of `parent`'s child list in O(1).
fn splice_children(arena: &mut FlatArena, parent: NodeIndex, range: ChildRange) {
    if range.first.0 == NO_INDEX {
        return;
    }
    set_next_sibling(arena, range.last, PieceHandle(NO_INDEX));
    let previous_last =
        node_at(arena, parent).map_or(PieceHandle(NO_INDEX), |node| node.last_child);
    if previous_last.0 == NO_INDEX {
        if let Some(node) = node_at_mut(arena, parent) {
            node.first_child = range.first;
            node.last_child = range.last;
        }
    } else {
        set_next_sibling(arena, previous_last, range.first);
        if let Some(node) = node_at_mut(arena, parent) {
            node.last_child = range.last;
        }
    }
}

/// Unlinks `target` from `parent`'s child list given its predecessor `prev` and successor `next`.
fn unlink_child(
    arena: &mut FlatArena,
    parent: NodeIndex,
    prev: PieceHandle,
    target: PieceHandle,
    next: PieceHandle,
) {
    if prev.0 == NO_INDEX {
        if let Some(node) = node_at_mut(arena, parent) {
            node.first_child = next;
        }
    } else {
        set_next_sibling(arena, prev, next);
    }
    if let Some(node) = node_at_mut(arena, parent)
        && node.last_child == target
    {
        node.last_child = prev;
    }
    set_next_sibling(arena, target, PieceHandle(NO_INDEX));
}

/// Returns the semantic node index stored for `node`, or `None` when flow tracking is inactive or absent.
fn semantic_id_of(arena: &FlatArena, node: NodeIndex) -> Option<SemanticNodeIndex> {
    arena
        .node_ids
        .get(usize::try_from(node.0).unwrap_or(usize::MAX))
        .copied()
        .filter(|id| id.0 != NO_INDEX)
}

/// Clears the semantic node index stored for `node` when flow tracking is active.
fn clear_semantic_id(arena: &mut FlatArena, node: NodeIndex) {
    if let Some(slot) = arena
        .node_ids
        .get_mut(usize::try_from(node.0).unwrap_or(usize::MAX))
    {
        *slot = SemanticNodeIndex(NO_INDEX);
    }
}

/// Shrinks an already-cleared `Vec` back to `cap` when its capacity exceeds `cap`.
fn shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

impl ryo_language::WalkScratch for OxcWalkScratch {
    fn reset_after_file(&mut self) {
        if self.allocator.capacity() > ALLOCATOR_RETAIN_BYTES {
            self.allocator = Allocator::default();
        } else {
            self.allocator.reset();
        }
        self.clear_and_shrink_leaf_scratch();
        self.clear_and_shrink_lazy_scratch();
    }
}

/// Creates a projection stack backed by reused `arena`/`decoded` storage and scratch handles.
fn visitor_stack<'buf>(
    track_nodes: TrackNodes,
    collect_decoded: CollectDecoded,
    capacity: ArenaCapacity,
    arena: &'buf mut FlatArena,
    decoded: &'buf mut Vec<OxcDecoded>,
    scratch: &'buf mut ScratchHandles<'_>,
) -> VisitorStack<'buf> {
    let node_cap = usize::from(capacity.nodes);
    let token_count = usize::from(capacity.tokens);
    let source_bytes = usize::from(capacity.source_bytes);
    arena.nodes.clear();
    if arena.nodes.capacity() < node_cap {
        arena.nodes.reserve(node_cap);
    }
    arena.leaves.clear();
    arena.properties.clear();
    if collect_decoded == CollectDecoded::Yes && arena.properties.capacity() < 4_usize {
        arena.properties.reserve(4_usize);
    }
    arena.text_pool.0.clear();
    if collect_decoded == CollectDecoded::Yes && arena.text_pool.0.capacity() < source_bytes {
        arena.text_pool.0.reserve(source_bytes);
    }
    arena.decoded_ranges.clear();
    if collect_decoded == CollectDecoded::Yes && arena.decoded_ranges.capacity() < token_count {
        arena.decoded_ranges.reserve(token_count);
    }
    arena.node_ids.clear();
    if track_nodes == TrackNodes::Yes && arena.node_ids.capacity() < node_cap {
        arena.node_ids.reserve(node_cap);
    }
    decoded.clear();
    if collect_decoded == CollectDecoded::Yes && decoded.capacity() < token_count {
        decoded.reserve(token_count);
    }
    VisitorStack {
        arena,
        open: scratch.open,
        root: None,
        decoded,
        deferred: None,
        sort_scratch: scratch.sibling,
        track_nodes,
        collect_decoded,
    }
}

/// Recycle parser memory and staging buffers at each phase boundary.
///
/// These operations belong to the storage owned by `OxcWalkScratch`. Only that
/// scratch type knows the allocator and the retained buffers that must be reset
/// together. The enclosing syntax adapter selects this storage via `SyntaxPort::Scratch`.
pub(crate) trait ArenaScratch {
    /// Takes the reusable `Allocator` out of `scratch` for a fresh parse.
    fn take_allocator(&mut self) -> Allocator;
    /// Returns `allocator` to `scratch` if within `ALLOCATOR_RETAIN_BYTES`, otherwise drops it.
    fn return_allocator(&mut self, allocator: Allocator);
    /// Clears and shrinks temporary leaf/decoded staging scratch right after `attach_leaves`.
    fn clear_and_shrink_leaf_scratch(&mut self);
    /// Clears and shrinks `FlatArena` scratch right after `out.tree(...)` completes.
    fn clear_and_shrink_arena_scratch(&mut self);
    /// Clears and shrinks `sorted_idents` after lazy semantic identifier lookup finishes.
    fn clear_and_shrink_sorted_idents(&mut self);
    /// Clears and shrinks lazy-pass scratch buffers after a lazy pass or file visit finishes.
    fn clear_and_shrink_lazy_scratch(&mut self);
}

impl ArenaScratch for OxcWalkScratch {
    /// Takes the reusable `Allocator` out of `scratch` for a fresh parse.
    fn take_allocator(&mut self) -> Allocator {
        std::mem::take(&mut self.allocator)
    }

    /// Returns `allocator` to `scratch` if within `ALLOCATOR_RETAIN_BYTES`, otherwise drops it.
    fn return_allocator(&mut self, mut allocator: Allocator) {
        if allocator.capacity() <= ALLOCATOR_RETAIN_BYTES {
            allocator.reset();
            self.allocator = allocator;
        }
    }

    /// Clears and shrinks temporary leaf/decoded staging scratch right after `attach_leaves`.
    fn clear_and_shrink_leaf_scratch(&mut self) {
        let items_cap = Count::from(ARENA_RETAIN_ITEMS);
        self.decoded.clear();
        shrink_vec(&mut self.decoded, items_cap);
        self.raw_leaves.clear();
        shrink_vec(&mut self.raw_leaves, items_cap);
    }

    /// Clears and shrinks `FlatArena` scratch right after `out.tree(...)` completes.
    fn clear_and_shrink_arena_scratch(&mut self) {
        let items_cap = Count::from(ARENA_RETAIN_ITEMS);
        self.arena.nodes.clear();
        shrink_vec(&mut self.arena.nodes, items_cap);
        self.arena.leaves.clear();
        shrink_vec(&mut self.arena.leaves, items_cap);
        self.arena.properties.clear();
        shrink_vec(&mut self.arena.properties, items_cap);
        self.arena.text_pool.0.clear();
        if self.arena.text_pool.0.capacity() > ARENA_RETAIN_TEXT_BYTES {
            self.arena.text_pool.0.shrink_to(ARENA_RETAIN_TEXT_BYTES);
        }
        self.arena.decoded_ranges.clear();
        shrink_vec(&mut self.arena.decoded_ranges, items_cap);
        self.arena.node_ids.clear();
        shrink_vec(&mut self.arena.node_ids, items_cap);
    }

    /// Clears and shrinks `sorted_idents` after lazy semantic identifier lookup finishes.
    fn clear_and_shrink_sorted_idents(&mut self) {
        let items_cap = Count::from(ARENA_RETAIN_ITEMS);
        self.sorted_idents.clear();
        shrink_vec(&mut self.sorted_idents, items_cap);
    }

    /// Clears and shrinks lazy-pass scratch buffers after a lazy pass or file visit finishes.
    fn clear_and_shrink_lazy_scratch(&mut self) {
        let items_cap = Count::from(ARENA_RETAIN_ITEMS);
        self.clear_and_shrink_arena_scratch();
        self.clear_and_shrink_sorted_idents();
        self.flow_open.clear();
        shrink_vec(&mut self.flow_open, items_cap);
        self.flow_sibling.clear();
        shrink_vec(&mut self.flow_sibling, items_cap);
        self.flow_draft.cfg_steps.clear();
        shrink_vec(&mut self.flow_draft.cfg_steps, items_cap);
        self.flow_draft.node_blocks.clear();
        shrink_vec(&mut self.flow_draft.node_blocks, items_cap);
        self.flow_draft.references.clear();
        shrink_vec(&mut self.flow_draft.references, items_cap);
        self.flow_draft.redeclarations.clear();
        shrink_vec(&mut self.flow_draft.redeclarations, items_cap);
        self.flow_positions.0.clear();
        shrink_vec(&mut self.flow_positions.0, items_cap);
    }
}

/// Checks whether `node` has a direct `Literal` AST child with exact byte range `span`.
fn has_literal_child(arena: &FlatArena, node: NodeIndex, span: Span) -> LiteralMatch {
    let mut cur = node_at(arena, node).map_or(PieceHandle(NO_INDEX), |entry| entry.first_child);
    while let Some(target) = piece_ref(cur) {
        if let PieceRef::Node(child_idx) = target
            && node_at(arena, child_idx)
                .is_some_and(|child| child.kind == Kind::Node(Node::Literal) && child.span == span)
        {
            return LiteralMatch::Present;
        }
        cur = next_sibling(arena, cur);
    }
    LiteralMatch::Absent
}

/// Assigns exact `FileTree` preorder node positions onto `positions[sem_id]` by walking `arena` in
/// the identical `(span.start, Reverse(span.end))` child order used by `NumberedWriter`.
fn assign_flow_positions(
    arena: &FlatArena,
    handle: PieceHandle,
    sibling_buf: &mut Vec<SiblingHandle>,
    next_node: &mut Position,
    positions: &mut [WrittenNodePosition],
) {
    let Some(PieceRef::Node(node_idx)) = piece_ref(handle) else {
        return;
    };
    let Some(&node) = node_at(arena, node_idx) else {
        return;
    };
    if !matches!(node.kind, Kind::Node(_)) {
        return;
    }
    let current = u32::from(*next_node);
    if let Some(sem_id) = semantic_id_of(arena, node_idx)
        && let Some(slot) = positions.get_mut(usize::try_from(sem_id.0).unwrap_or(usize::MAX))
    {
        *slot = WrittenNodePosition(current);
    }
    *next_node = Position::from(current.saturating_add(1_u32));
    let base = sibling_buf.len();
    let mut cur = node.first_child;
    while cur.0 != NO_INDEX {
        sibling_buf.push(SiblingHandle(cur.0));
        cur = next_sibling(arena, cur);
    }
    if let Some(slice) = sibling_buf.get_mut(base..) {
        slice.sort_by_key(|&raw| {
            let span = span_of(arena, PieceHandle(raw.0));
            (span.start, std::cmp::Reverse(span.end))
        });
    }
    let count = sibling_buf.len().saturating_sub(base);
    for idx in 0..count {
        if let Some(&raw) = sibling_buf.get(base + idx) {
            assign_flow_positions(arena, PieceHandle(raw.0), sibling_buf, next_node, positions);
        }
    }
    sibling_buf.truncate(base);
}

/// Insert a token into the innermost containing node.
pub(crate) trait LeafPlacement {
    /// Put a leaf under the first deepest AST node containing its range, iteratively without stack recursion.
    fn insert_leaf(
        &self,
        arena: &mut FlatArena,
        cursors: &mut [SiblingHandle],
        root: NodeIndex,
        raw: RawLeaf,
    );
}

impl<I: ryo_language::Instruments> LeafPlacement for ArenaService<I> {
    /// Put a leaf under the first deepest AST node containing its range, iteratively without stack recursion.
    fn insert_leaf(
        &self,
        arena: &mut FlatArena,
        cursors: &mut [SiblingHandle],
        root: NodeIndex,
        mut raw: RawLeaf,
    ) {
        let mut current = root;
        loop {
            let Some(node_kind) = node_at(arena, current).map(|node| node.kind) else {
                return;
            };
            if node_kind == Kind::Node(Node::JSXAttribute)
                && raw.kind == Kind::Token(Token::String)
                && has_literal_child(arena, current, raw.span) == LiteralMatch::Present
            {
                raw.kind = Kind::Token(Token::JsxText);
            }
            let cursor_slot = usize::try_from(current.0).unwrap_or(usize::MAX);
            let mut cursor = cursors
                .get(cursor_slot)
                .map_or(PieceHandle(NO_INDEX), |handle| PieceHandle(handle.0));
            let mut descend = None;
            while let Some(target) = piece_ref(cursor) {
                let child_idx = match target {
                    PieceRef::Leaf(_) => {
                        cursor = next_sibling(arena, cursor);
                        if let Some(slot) = cursors.get_mut(cursor_slot) {
                            *slot = SiblingHandle(cursor.0);
                        }
                        continue;
                    }
                    PieceRef::Node(index) => index,
                };
                let Some(child) = node_at_mut(arena, child_idx) else {
                    break;
                };
                if child.kind == Kind::Node(Node::TemplateElement)
                    && raw.kind == Kind::Token(Token::Template)
                    && raw.span.start <= child.span.start
                    && child.span.end <= raw.span.end
                {
                    child.span = raw.span;
                }
                let is_node = matches!(child.kind, Kind::Node(_));
                if is_node && child.span.start <= raw.span.start && child.span.end >= raw.span.end {
                    descend = Some(child_idx);
                    break;
                }
                if is_node && child.span.start > raw.span.start {
                    break;
                }
                cursor = child.next_sibling;
                if let Some(slot) = cursors.get_mut(cursor_slot) {
                    *slot = SiblingHandle(cursor.0);
                }
            }
            if let Some(child_idx) = descend {
                current = child_idx;
                continue;
            }
            if node_kind == Kind::Node(Node::JSXIdentifier)
                && matches!(raw.kind, Kind::Token(Token::Identifier | Token::Keyword))
            {
                raw.kind = Kind::Token(Token::JsxIdentifier);
            }
            if node_kind == Kind::Node(Node::Identifier)
                && raw.kind == Kind::Token(Token::Keyword)
                && raw.decoded.0 == NO_INDEX
            {
                raw.kind = Kind::Token(Token::Identifier);
            }
            let leaf_idx = alloc_leaf(arena, raw);
            append_child(arena, current, leaf_handle(leaf_idx));
            return;
        }
    }
}

/// Read projected pieces and text in source order.
pub(crate) trait ArenaRead {
    /// Resolve a tagged handle to its node or token.
    fn piece(&self, arena: &FlatArena, handle: PieceHandle) -> Option<ProjectedPiece>;
    /// Extend the reusable sibling list with the sorted children of this node.
    fn children(&self, arena: &FlatArena, first: PieceHandle, children: &mut Vec<SiblingHandle>);
    /// Returns the `Kind` and `Span` of `handle`.
    fn kind_and_span_of(&self, arena: &FlatArena, handle: PieceHandle) -> ChildSpan;
    /// Slices `range` out of `pool` as borrowed `NameText`.
    fn pooled_text<'a>(&self, pool: &'a TextPool, range: TextRange) -> NameText<'a>;
}

impl<I: ryo_language::Instruments> ArenaRead for ArenaService<I> {
    /// Resolve a tagged handle to its node or token.
    fn piece(&self, arena: &FlatArena, handle: PieceHandle) -> Option<ProjectedPiece> {
        match piece_ref(handle)? {
            PieceRef::Node(index) => node_at(arena, index).copied().map(ProjectedPiece::Node),
            PieceRef::Leaf(index) => leaf_at(arena, index).copied().map(ProjectedPiece::Leaf),
        }
    }
    /// Extend the reusable sibling list with the sorted children of this node.
    fn children(&self, arena: &FlatArena, first: PieceHandle, children: &mut Vec<SiblingHandle>) {
        let base = children.len();
        let mut cur = first;
        while cur.0 != NO_INDEX {
            children.push(SiblingHandle(cur.0));
            cur = next_sibling(arena, cur);
        }
        if let Some(slice) = children.get_mut(base..) {
            slice.sort_by_key(|&raw| {
                let span = span_of(arena, PieceHandle(raw.0));
                (span.start, std::cmp::Reverse(span.end))
            });
        }
    }
    /// Returns the `Kind` and `Span` of `handle`.
    fn kind_and_span_of(&self, arena: &FlatArena, handle: PieceHandle) -> ChildSpan {
        match piece_ref(handle) {
            Some(PieceRef::Leaf(index)) => leaf_at(arena, index).map_or(
                ChildSpan {
                    kind: Kind::Extra(Extra::Error),
                    span: Span::new(0_u32, 0_u32),
                },
                |leaf| ChildSpan {
                    kind: leaf.kind,
                    span: leaf.span,
                },
            ),
            Some(PieceRef::Node(index)) => node_at(arena, index).map_or(
                ChildSpan {
                    kind: Kind::Extra(Extra::Error),
                    span: Span::new(0_u32, 0_u32),
                },
                |node| ChildSpan {
                    kind: node.kind,
                    span: node.span,
                },
            ),
            None => ChildSpan {
                kind: Kind::Extra(Extra::Error),
                span: Span::new(0_u32, 0_u32),
            },
        }
    }

    /// Slices `range` out of `pool` as borrowed `NameText`.
    fn pooled_text<'a>(&self, pool: &'a TextPool, range: TextRange) -> NameText<'a> {
        NameText::from(
            pool.0
                .get(
                    usize::try_from(range.0.start).unwrap_or(usize::MAX)
                        ..usize::try_from(range.0.end).unwrap_or(usize::MAX),
                )
                .unwrap_or_default(),
        )
    }
}

/// A resolved arena handle.
pub(crate) enum ProjectedPiece {
    /// An interior syntax node.
    Node(FlatNode),
    /// A terminal token.
    Leaf(FlatLeaf),
}

/// Map semantic node identifiers to positions in the numbered tree.
pub(crate) trait FlowArena {
    /// Projects `program` into `scratch.arena` with `TrackNodes::Yes` to record semantic `NodeId`s.
    fn project_flow_root(
        &self,
        program: &oxc_ast::ast::Program<'_>,
        node_count: Count,
        scratch: &mut OxcWalkScratch,
    ) -> NodeIndex;
    /// Assign positions in the same order as the tree writer.
    fn assign_positions(&self, scratch: &mut OxcWalkScratch, root: NodeIndex) -> Position;
}

impl<I: ryo_language::Instruments> FlowArena for ArenaService<I> {
    /// Projects `program` into `scratch.arena` with `TrackNodes::Yes` to record semantic `NodeId`s.
    fn project_flow_root(
        &self,
        program: &oxc_ast::ast::Program<'_>,
        node_count: Count,
        scratch: &mut OxcWalkScratch,
    ) -> NodeIndex {
        scratch.flow_open.clear();
        scratch.flow_sibling.clear();
        let mut handles = ScratchHandles {
            open: &mut scratch.flow_open,
            sibling: &mut scratch.flow_sibling,
        };
        let mut projection = visitor_stack(
            TrackNodes::Yes,
            CollectDecoded::No,
            ArenaCapacity {
                nodes: Count::from(usize::from(node_count).saturating_add(16_usize)),
                tokens: Count::from(0_usize),
                source_bytes: Count::from(0_usize),
            },
            &mut scratch.arena,
            &mut scratch.decoded,
            &mut handles,
        );
        projection.visit_program(program);
        projection.root.unwrap_or(NodeIndex(0_u32))
    }

    /// Assign positions in the same order as the tree writer.
    fn assign_positions(&self, scratch: &mut OxcWalkScratch, root: NodeIndex) -> Position {
        let mut next_node = Position::from(0_u32);
        assign_flow_positions(
            &scratch.arena,
            node_handle(root),
            &mut scratch.flow_sibling,
            &mut next_node,
            &mut scratch.flow_positions.0,
        );
        next_node
    }
}

/// Build the syntax node arena and its sorted decoded token index.
pub(crate) trait SyntaxArena {
    /// Build the syntax node arena and its sorted decoded token index.
    fn build_arena(
        &self,
        parsed: &ParserReturn<'_>,
        source: NameText<'_>,
        source_type: oxc_span::SourceType,
        length: Offset,
        scratch: &mut OxcWalkScratch,
        handles: &mut ScratchHandles<'_>,
    ) -> NodeIndex;
}

impl<I: ryo_language::Instruments> SyntaxArena for ArenaService<I> {
    fn build_arena(
        &self,
        parsed: &ParserReturn<'_>,
        source: NameText<'_>,
        source_type: oxc_span::SourceType,
        length: Offset,
        scratch: &mut OxcWalkScratch,
        handles: &mut ScratchHandles<'_>,
    ) -> NodeIndex {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OxcPasses.build_arena)
            )));
        let source_str = <&str>::from(source);
        let root = {
            let token_count = parsed.tokens.len();
            let node_cap = token_count
                .saturating_add(token_count / 2_usize)
                .saturating_add(16_usize);
            let mut projection = visitor_stack(
                TrackNodes::No,
                CollectDecoded::Yes,
                ArenaCapacity {
                    nodes: Count::from(node_cap),
                    tokens: Count::from(token_count),
                    source_bytes: Count::from(source_str.len()),
                },
                &mut scratch.arena,
                &mut scratch.decoded,
                handles,
            );
            projection.visit_program(&parsed.program);
            projection.root.unwrap_or(NodeIndex(0_u32))
        };
        scratch
            .decoded
            .sort_unstable_by_key(|entry| (entry.span.start, entry.span.end));

        // Preserve the measured build phase. Root metadata belongs to the enclosing read.
        self.instruments.leave(mark, &[]);
        let root_prop_head =
            node_at(&scratch.arena, root).map_or(PropIndex(NO_INDEX), |node| node.first_prop);
        let flag_prop = push_prop(
            &mut scratch.arena,
            root_prop_head,
            TYPESCRIPT_SYNTAX_FLAG,
            PropValue::Static(NameText::from(if source_type.is_typescript() {
                RAISED_FLAG
            } else {
                LOWERED_FLAG
            })),
        );
        if let Some(root_node) = node_at_mut(&mut scratch.arena, root) {
            root_node.span = Span::new(0_u32, u32::from(length));
            root_node.first_prop = flag_prop;
        }
        root
    }
}
