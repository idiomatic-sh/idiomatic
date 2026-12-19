//! Low-level flat-arena operations: handle decoding, intrusive child/property lists, and pooled text slicing.
use super::super::constants::{
    ALLOCATOR_RETAIN_BYTES, ARENA_RETAIN_ITEMS, ARENA_RETAIN_TEXT_BYTES, IMPORT_OPTIONS_KEY,
    LEAF_TAG, NO_INDEX,
};
use super::super::types::{
    ArenaCapacity, ChildRange, ChildSpan, CollectDecoded, DecodedIndex, FlatArena, FlatLeaf,
    FlatNode, FlatProp, LeafIndex, NodeIndex, OxcBuffers, OxcDecoded, PieceHandle, PieceRef,
    PropIndex, PropValue, RawLeaf, ScratchHandles, SemanticNodeIndex, TextPool, TextRange,
    TrackNodes, VisitDepth,
};
use super::{ArenaState, SyntaxOxcPassReader, VisitorSession};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::SiblingHandle;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::Program;
use oxc_ast_visit::Visit as _;
use oxc_parser::ParserReturn;
use oxc_span::{GetSpan as _, Span};
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::PropertyId;
use std::cmp::Reverse;

/// Converts an AST `NodeIndex` into a `PieceHandle`.
pub(in super::super) const fn node_handle(index: NodeIndex) -> PieceHandle {
    PieceHandle(index.0)
}

/// Converts a `LeafIndex` into a tagged `PieceHandle`.
pub(in super::super) const fn leaf_handle(index: LeafIndex) -> PieceHandle {
    PieceHandle(index.0 | LEAF_TAG)
}

/// Decodes a `PieceHandle` into a `PieceRef`, returning `None` for `NO_INDEX`.
pub(in super::super) const fn piece_ref(handle: PieceHandle) -> Option<PieceRef> {
    if handle.0 == NO_INDEX {
        None
    } else if (handle.0 & LEAF_TAG) != 0_u32 {
        Some(PieceRef::Leaf(LeafIndex(handle.0 & !LEAF_TAG)))
    } else {
        Some(PieceRef::Node(NodeIndex(handle.0)))
    }
}

/// Borrows the `FlatNode` at `index`.
pub(in super::super) fn node_at(arena: &FlatArena, index: NodeIndex) -> Option<&FlatNode> {
    arena
        .nodes
        .get(usize::try_from(index.0).unwrap_or(usize::MAX))
}

/// Mutably borrows the `FlatNode` at `index`.
pub(in super::super) fn node_at_mut(
    arena: &mut FlatArena,
    index: NodeIndex,
) -> Option<&mut FlatNode> {
    arena
        .nodes
        .get_mut(usize::try_from(index.0).unwrap_or(usize::MAX))
}

/// Borrows the `FlatLeaf` at `index`.
pub(in super::super) fn leaf_at(arena: &FlatArena, index: LeafIndex) -> Option<&FlatLeaf> {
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
pub(in super::super) fn next_sibling(arena: &FlatArena, handle: PieceHandle) -> PieceHandle {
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
pub(in super::super) fn set_next_sibling(
    arena: &mut FlatArena,
    handle: PieceHandle,
    next: PieceHandle,
) {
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
pub(in super::super) fn span_of(arena: &FlatArena, handle: PieceHandle) -> Span {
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

/// Returns the `Kind` and `Span` of `handle`.
pub(in super::super) fn kind_and_span_of(arena: &FlatArena, handle: PieceHandle) -> ChildSpan {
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
pub(in super::super) fn pooled_text(pool: &TextPool, range: TextRange) -> NameText<'_> {
    NameText::from(
        pool.0
            .get(
                usize::try_from(range.0.start).unwrap_or(usize::MAX)
                    ..usize::try_from(range.0.end).unwrap_or(usize::MAX),
            )
            .unwrap_or_default(),
    )
}

/// Copies `text` into `arena.text_pool` and returns its `TextRange`.
pub(in super::super) fn intern_text(arena: &mut FlatArena, text: NameText<'_>) -> TextRange {
    let start = u32::try_from(arena.text_pool.0.len()).unwrap_or(u32::MAX);
    arena.text_pool.0.push_str(<&str>::from(text));
    let end = u32::try_from(arena.text_pool.0.len()).unwrap_or(u32::MAX);
    TextRange(Span::new(start, end))
}

/// Copies `text` into `arena.text_pool`, records its `TextRange` in `arena.decoded_ranges`, and returns its `DecodedIndex`.
pub(in super::super) fn push_decoded(arena: &mut FlatArena, text: NameText<'_>) -> DecodedIndex {
    let range = intern_text(arena, text);
    let idx = DecodedIndex(u32::try_from(arena.decoded_ranges.len()).unwrap_or(NO_INDEX));
    arena.decoded_ranges.push(range);
    idx
}

/// Prepends one `FlatProp` to a node's property list and returns the new `PropIndex` head.
pub(in super::super) fn push_prop(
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
pub(in super::super) fn alloc_node(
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
pub(in super::super) fn alloc_leaf(arena: &mut FlatArena, raw: RawLeaf) -> LeafIndex {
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
pub(in super::super) fn append_child(arena: &mut FlatArena, parent: NodeIndex, child: PieceHandle) {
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
pub(in super::super) fn splice_children(
    arena: &mut FlatArena,
    parent: NodeIndex,
    range: ChildRange,
) {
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
pub(in super::super) fn unlink_child(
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
pub(in super::super) fn semantic_id_of(
    arena: &FlatArena,
    node: NodeIndex,
) -> Option<SemanticNodeIndex> {
    arena
        .node_ids
        .get(usize::try_from(node.0).unwrap_or(usize::MAX))
        .copied()
        .filter(|id| id.0 != NO_INDEX)
}

/// Clears the semantic node index stored for `node` when flow tracking is active.
pub(in super::super) fn clear_semantic_id(arena: &mut FlatArena, node: NodeIndex) {
    if let Some(slot) = arena
        .node_ids
        .get_mut(usize::try_from(node.0).unwrap_or(usize::MAX))
    {
        *slot = SemanticNodeIndex(NO_INDEX);
    }
}

/// Takes the reusable `Allocator` out of `buffers` for a fresh parse.
#[inline]
pub(in super::super) fn take_allocator(buffers: &mut OxcBuffers) -> Allocator {
    std::mem::take(&mut buffers.allocator)
}

/// Returns `allocator` to `buffers` if within `ALLOCATOR_RETAIN_BYTES`, otherwise drops it.
#[inline]
pub(in super::super) fn return_allocator(buffers: &mut OxcBuffers, mut allocator: Allocator) {
    if allocator.capacity() <= ALLOCATOR_RETAIN_BYTES {
        allocator.reset();
        buffers.allocator = allocator;
    }
}

/// Shrinks an already-cleared `Vec` back to `cap` when its capacity exceeds `cap`.
fn shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

/// Clears and shrinks temporary leaf/decoded staging buffers right after `attach_leaves`.
pub(in super::super) fn clear_and_shrink_leaf_scratch(buffers: &mut OxcBuffers) {
    let items_cap = Count::from(ARENA_RETAIN_ITEMS);
    buffers.decoded.clear();
    shrink_vec(&mut buffers.decoded, items_cap);
    buffers.raw_leaves.clear();
    shrink_vec(&mut buffers.raw_leaves, items_cap);
}

/// Clears and shrinks `FlatArena` buffers right after `out.tree(...)` completes.
pub(in super::super) fn clear_and_shrink_arena_scratch(buffers: &mut OxcBuffers) {
    let items_cap = Count::from(ARENA_RETAIN_ITEMS);
    buffers.arena.nodes.clear();
    shrink_vec(&mut buffers.arena.nodes, items_cap);
    buffers.arena.leaves.clear();
    shrink_vec(&mut buffers.arena.leaves, items_cap);
    buffers.arena.properties.clear();
    shrink_vec(&mut buffers.arena.properties, items_cap);
    buffers.arena.text_pool.0.clear();
    if buffers.arena.text_pool.0.capacity() > ARENA_RETAIN_TEXT_BYTES {
        buffers.arena.text_pool.0.shrink_to(ARENA_RETAIN_TEXT_BYTES);
    }
    buffers.arena.decoded_ranges.clear();
    shrink_vec(&mut buffers.arena.decoded_ranges, items_cap);
    buffers.arena.node_ids.clear();
    shrink_vec(&mut buffers.arena.node_ids, items_cap);
}

/// Clears and shrinks `sorted_idents` after lazy semantic identifier lookup finishes.
pub(in super::super) fn clear_and_shrink_sorted_idents(buffers: &mut OxcBuffers) {
    let items_cap = Count::from(ARENA_RETAIN_ITEMS);
    buffers.sorted_idents.clear();
    shrink_vec(&mut buffers.sorted_idents, items_cap);
}

/// Clears and shrinks lazy-pass buffers after a lazy pass or file visit finishes.
pub(in super::super) fn clear_and_shrink_lazy_scratch(buffers: &mut OxcBuffers) {
    let items_cap = Count::from(ARENA_RETAIN_ITEMS);
    clear_and_shrink_arena_scratch(buffers);
    clear_and_shrink_sorted_idents(buffers);
    buffers.flow_open.clear();
    shrink_vec(&mut buffers.flow_open, items_cap);
    buffers.flow_sibling.clear();
    shrink_vec(&mut buffers.flow_sibling, items_cap);
    buffers.flow_draft.cfg_steps.clear();
    shrink_vec(&mut buffers.flow_draft.cfg_steps, items_cap);
    buffers.flow_draft.node_blocks.clear();
    shrink_vec(&mut buffers.flow_draft.node_blocks, items_cap);
    buffers.flow_draft.references.clear();
    shrink_vec(&mut buffers.flow_draft.references, items_cap);
    buffers.flow_draft.redeclarations.clear();
    shrink_vec(&mut buffers.flow_draft.redeclarations, items_cap);
    buffers.flow_positions.0.clear();
    shrink_vec(&mut buffers.flow_positions.0, items_cap);
}

/// Retain small allocators and drop exceptionally large file buffers.
pub(in super::super) fn release(buffers: &mut OxcBuffers) {
    if buffers.allocator.capacity() > ALLOCATOR_RETAIN_BYTES {
        buffers.allocator = Allocator::default();
    } else {
        buffers.allocator.reset();
    }
    clear_and_shrink_leaf_scratch(buffers);
    clear_and_shrink_lazy_scratch(buffers);
}
/// Stably sorts `piece`'s child list by `(start, Reverse(end))` reusing `buffers`.
fn sort_children(arena: &mut FlatArena, piece: NodeIndex, buffers: &mut Vec<SiblingHandle>) {
    let Some(range) = node_at(arena, piece).map(|node| ChildRange {
        first: node.first_child,
        last: node.last_child,
    }) else {
        return;
    };
    if range.first.0 == NO_INDEX || range.first == range.last {
        return;
    }
    let second = next_sibling(arena, range.first);
    if second == range.last {
        let first_span = span_of(arena, range.first);
        let second_span = span_of(arena, second);
        if (second_span.start, Reverse(second_span.end))
            < (first_span.start, Reverse(first_span.end))
        {
            set_next_sibling(arena, second, range.first);
            set_next_sibling(arena, range.first, PieceHandle(NO_INDEX));
            if let Some(node) = node_at_mut(arena, piece) {
                node.first_child = second;
                node.last_child = range.first;
            }
        }
        return;
    }
    let first_span = span_of(arena, range.first);
    let mut prev_key = (first_span.start, Reverse(first_span.end));
    let mut cursor = second;
    let mut sorted = true;
    while cursor.0 != NO_INDEX {
        let span = span_of(arena, cursor);
        let key = (span.start, Reverse(span.end));
        if key < prev_key {
            sorted = false;
            break;
        }
        prev_key = key;
        cursor = next_sibling(arena, cursor);
    }
    if sorted {
        return;
    }
    buffers.clear();
    let mut cur = range.first;
    while cur.0 != NO_INDEX {
        buffers.push(SiblingHandle(cur.0));
        cur = next_sibling(arena, cur);
    }
    buffers.sort_by_key(|&handle| {
        let span = span_of(arena, PieceHandle(handle.0));
        (span.start, Reverse(span.end))
    });
    for pair in buffers.windows(2) {
        if let [left, right] = *pair {
            set_next_sibling(arena, PieceHandle(left.0), PieceHandle(right.0));
        }
    }
    if let (Some(&new_first), Some(&new_last)) = (buffers.first(), buffers.last()) {
        set_next_sibling(arena, PieceHandle(new_last.0), PieceHandle(NO_INDEX));
        if let Some(node) = node_at_mut(arena, piece) {
            node.first_child = PieceHandle(new_first.0);
            node.last_child = PieceHandle(new_last.0);
        }
    }
    buffers.clear();
}

impl ArenaState<'_> {
    /// Postpone closing the node until the typed visitor has normalized it.
    pub(in super::super) fn defer(&mut self) -> Option<VisitDepth> {
        self.deferred.replace(VisitDepth(self.open.len()))
    }

    /// Restore nesting and return the completed piece for normalization.
    pub(in super::super) fn finish(&mut self, previous: Option<VisitDepth>) -> Option<NodeIndex> {
        self.deferred = previous;
        self.open.pop().map(|piece| NodeIndex(piece.0))
    }

    /// Preserve source ordering while attaching a completed standard node or transparent wrapper without extra allocation.
    pub(in super::super) fn attach(&mut self, piece: NodeIndex) {
        sort_children(self.arena, piece, self.sort_scratch);
        let Some((kind, children)) = node_at(self.arena, piece).map(|node| {
            (
                node.kind,
                ChildRange {
                    first: node.first_child,
                    last: node.last_child,
                },
            )
        }) else {
            return;
        };
        if let Some(&parent) = self.open.last() {
            let parent = NodeIndex(parent.0);
            if matches!(kind, Kind::Node(_)) {
                append_child(self.arena, parent, node_handle(piece));
            } else {
                splice_children(self.arena, parent, children);
            }
        } else if matches!(kind, Kind::Node(_)) {
            if self.root.is_none() {
                *self.root = Some(piece);
            }
        } else {
            let mut cur = children.first;
            while let Some(target) = piece_ref(cur) {
                let next = next_sibling(self.arena, cur);
                if let PieceRef::Node(child_idx) = target
                    && self.root.is_none()
                {
                    *self.root = Some(child_idx);
                }
                cur = next;
            }
        }
    }

    /// The meta and the property of a meta property at `span` (`import.meta`, `new.target`).
    pub(in super::super) fn meta_words(
        &mut self,
        span: Span,
        words: [NameText<'static>; 2],
    ) -> [NodeIndex; 2] {
        let [meta, property] = words;
        let meta_end = span.start + u32::try_from(<&str>::from(meta).len()).unwrap_or(0_u32);
        let property_start =
            span.end - u32::try_from(<&str>::from(property).len()).unwrap_or(0_u32);
        let spans = [
            Span::new(span.start, meta_end),
            Span::new(property_start, span.end),
        ];
        if self.collect_decoded == CollectDecoded::Yes {
            for (word, word_span) in words.into_iter().zip(spans) {
                let range = push_decoded(self.arena, word);
                self.decoded.push(OxcDecoded {
                    span: word_span,
                    range,
                    token_kind: Token::Identifier,
                });
            }
        }
        let track_nodes = self.track_nodes;
        spans.map(|word_span| {
            alloc_node(
                self.arena,
                track_nodes,
                Kind::Node(Node::Identifier),
                word_span,
                PropIndex(NO_INDEX),
                SemanticNodeIndex(NO_INDEX),
            )
        })
    }

    /// Records parser-decoded spellings for identifiers, private identifiers, templates, and strings.
    pub(in super::super) fn collect_decoded_for_node(&mut self, kind: AstKind<'_>) {
        if let Some(value) = kind.identifier_name() {
            let span = kind.span();
            let import_options = value == IMPORT_OPTIONS_KEY
                && self
                    .open
                    .iter()
                    .rev()
                    .take(3)
                    .filter_map(|&idx| node_at(self.arena, NodeIndex(idx.0)).map(|node| node.kind))
                    .eq([
                        Kind::Node(Node::Property),
                        Kind::Node(Node::ObjectExpression),
                        Kind::Node(Node::TSImportType),
                    ]);
            let written = <&str>::from(self.source).get(
                usize::try_from(span.start).unwrap_or(usize::MAX)
                    ..usize::try_from(span.end).unwrap_or(usize::MAX),
            );
            if import_options
                || written != Some(value.as_str())
                || matches!(value.as_str(), "true" | "false" | "null")
            {
                let range = push_decoded(self.arena, NameText::from(value.as_str()));
                self.decoded.push(OxcDecoded {
                    span,
                    range,
                    token_kind: if import_options {
                        Token::Keyword
                    } else {
                        Token::Identifier
                    },
                });
            }
        }
        if let Some(value) = kind.as_private_identifier() {
            let range = push_decoded(self.arena, NameText::from(value.name.as_str()));
            self.decoded.push(OxcDecoded {
                span: value.span,
                range,
                token_kind: Token::PrivateIdentifier,
            });
        }
        if let AstKind::TemplateLiteral(template) = kind
            && template.expressions.is_empty()
            && !self.open.last().is_some_and(|&idx| {
                node_at(self.arena, NodeIndex(idx.0))
                    .is_some_and(|node| node.kind == Kind::Node(Node::TaggedTemplateExpression))
            })
            && let [quasi] = template.quasis.as_slice()
            && let Some(cooked) = &quasi.value.cooked
        {
            let range = push_decoded(self.arena, NameText::from(cooked.as_str()));
            self.decoded.push(OxcDecoded {
                span: template.span,
                range,
                token_kind: Token::Template,
            });
        }
        if let AstKind::StringLiteral(literal) = kind {
            let range = push_decoded(self.arena, NameText::from(literal.value.as_str()));
            self.decoded.push(OxcDecoded {
                span: literal.span,
                range,
                token_kind: Token::String,
            });
        }
    }
}

/// Build the syntax node arena and its sorted decoded token index.
pub(in super::super) trait SyntaxArenaServicePort {
    /// Build the syntax node arena and its sorted decoded token index.
    fn build_arena(
        &self,
        parsed: &ParserReturn<'_>,
        source: NameText<'_>,
        buffers: &mut OxcBuffers,
        handles: ScratchHandles<'_>,
    ) -> NodeIndex;

    /// Project `program` into `buffers.arena` with `TrackNodes::Yes` to record semantic `NodeId`s.
    fn project_flow_root(
        &self,
        program: &Program<'_>,
        node_count: Count,
        buffers: &mut OxcBuffers,
    ) -> NodeIndex;
}
impl<I: Instruments, T> SyntaxArenaServicePort for SyntaxOxcPassReader<'_, I, T>
where
    Self: VisitorSession,
{
    fn build_arena(
        &self,
        parsed: &ParserReturn<'_>,
        source: NameText<'_>,
        buffers: &mut OxcBuffers,
        handles: ScratchHandles<'_>,
    ) -> NodeIndex {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcPassReader.build_arena)
        )));
        let source_str = <&str>::from(source);
        let token_count = parsed.tokens.len();
        let node_cap = token_count
            .saturating_add(token_count / 2_usize)
            .saturating_add(16_usize);
        let mut root = None;
        let mut visitor = <Self as VisitorSession>::Arena::from((
            source,
            TrackNodes::No,
            CollectDecoded::Yes,
            ArenaCapacity {
                nodes: Count::from(node_cap),
                tokens: Count::from(token_count),
                source_bytes: Count::from(source_str.len()),
            },
            &mut buffers.arena,
            &mut buffers.decoded,
            &mut root,
            handles,
        ));
        visitor.visit_program(&parsed.program);
        drop(visitor);
        let root = root.unwrap_or(NodeIndex(0_u32));
        buffers
            .decoded
            .sort_unstable_by_key(|entry| (entry.span.start, entry.span.end));

        self.instruments.leave(mark, &[]);
        root
    }

    fn project_flow_root(
        &self,
        program: &Program<'_>,
        node_count: Count,
        buffers: &mut OxcBuffers,
    ) -> NodeIndex {
        buffers.flow_open.clear();
        buffers.flow_sibling.clear();
        let handles = ScratchHandles {
            open: &mut buffers.flow_open,
            sibling: &mut buffers.flow_sibling,
        };
        let mut root = None;
        let mut visitor = <Self as VisitorSession>::Arena::from((
            NameText::from(""),
            TrackNodes::Yes,
            CollectDecoded::No,
            ArenaCapacity {
                nodes: Count::from(usize::from(node_count).saturating_add(16_usize)),
                tokens: Count::from(0_usize),
                source_bytes: Count::from(0_usize),
            },
            &mut buffers.arena,
            &mut buffers.decoded,
            &mut root,
            handles,
        ));
        visitor.visit_program(program);
        drop(visitor);
        root.unwrap_or(NodeIndex(0_u32))
    }
}
