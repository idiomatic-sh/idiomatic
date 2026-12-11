//! Writes the finished flat Oxc projection into the engine's numbered `FileTreeWriter`, reusing flat sibling stacks.

use super::super::arena::service::{
    kind_and_span_of, leaf_at, next_sibling, node_at, node_handle, piece_ref, pooled_text,
    semantic_id_of, span_of,
};
use super::super::constants::NO_INDEX;
use super::super::patterns::service::written_numbered_patterns;
use super::super::types::{
    Carrier, FlatArena, FlowDraft, Hosting, LeafIndex, NodeIndex, NodePositions, PieceHandle,
    PieceRef, PropIndex, PropValue, ScratchHandles, TextPool, WrittenNodePosition,
};
use crate::domain::fields::interface::Fields as _;
use crate::domain::fields::service::FieldsService;
use crate::domain::fields::types::{ChildFamily, ChildIndex};
use crate::domain::file_view::types::{DecodedEntry, TokenOrdinal};
use crate::domain::numbered_fields::interface::NumberedFields as _;
use crate::domain::numbered_fields::service::NumberedFieldsService;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::types::{
    FlowPresence, FlowWant, PatternWant, SemanticWant, SiblingHandle, WalkBuffers, Wants,
};
use oxc_allocator::Allocator;
use ryo_language::{
    Decoded as _, DecodedService, FieldCode, FileTreeWriter, FloatBuffer, FlowMemberFact,
    FlowStepFact, NameText, Offset, Position, SyntaxAcceptance, TreeWrite as _,
};

/// Writes the projected flat Oxc tree, control flow, patterns, and diagnostics into `FileTreeWriter` and `WalkBuffers`.
pub(in super::super) struct NumberedWriter<'b, 't, 'buf> {
    /// The file tree writer for the current file.
    builder: &'b mut FileTreeWriter<'t>,
    /// Reusable per-worker scratch buffers.
    buffers: &'buf mut WalkBuffers,
    /// What optional facts the walk requested.
    wants: Wants,
}

impl<'b, 't, 'buf> NumberedWriter<'b, 't, 'buf> {
    /// Creates a numbered writer over `builder` and clears `buffers` while retaining capacities.
    pub(in super::super) fn new(
        builder: &'b mut FileTreeWriter<'t>,
        buffers: &'buf mut WalkBuffers,
        wants: Wants,
    ) -> Self {
        buffers.flow.blocks.clear();
        buffers.flow.edges.clear();
        buffers.flow.steps.clear();
        buffers.flow.members.clear();
        buffers.has_flow = FlowPresence::Absent;
        buffers.patterns.clear();
        buffers.decoded.texts.0.clear();
        buffers.decoded.places.clear();
        buffers.sibling_pieces.clear();
        buffers.open_nodes.clear();
        buffers.sibling_kinds.clear();
        buffers.sibling_starts.clear();
        buffers.sibling_ends.clear();
        Self {
            builder,
            buffers,
            wants,
        }
    }

    /// Whether the walk asked for control-flow facts.
    pub(in super::super) const fn needs_flow(&self) -> FlowWant {
        self.wants.flow
    }

    /// Whether the walk asked for regular-expression pattern facts.
    pub(in super::super) const fn needs_patterns(&self) -> PatternWant {
        self.wants.patterns
    }

    /// Whether the walk asked for `oxc_semantic` scoping or semantic early-error checks.
    pub(in super::super) const fn needs_semantics(&self) -> SemanticWant {
        self.wants.semantics
    }

    /// Records a syntax or semantic diagnostic on the file tree.
    pub(in super::super) fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.builder.diagnose(start, end, message);
    }

    /// Provides mutable access to the reusable handle scratch buffers before tree writing.
    pub(in super::super) fn scratch_handles(&mut self) -> ScratchHandles<'_> {
        ScratchHandles {
            open: &mut self.buffers.open_nodes,
            sibling: &mut self.buffers.sibling_pieces,
        }
    }

    /// Provides mutable access to the reusable sibling buffer for cursor tracking during leaf attachment.
    pub(in super::super) fn sibling_scratch(&mut self) -> &mut Vec<SiblingHandle> {
        &mut self.buffers.sibling_pieces
    }

    /// Writes the projected `FlatArena` tree into `self.builder` using reusable sibling stacks.
    pub(in super::super) fn tree(
        &mut self,
        arena: &mut FlatArena,
        root: NodeIndex,
        positions: &mut [WrittenNodePosition],
        source: NameText<'_>,
    ) {
        let mut state = WriteState {
            nodes: Position::from(0_u32),
            tokens: TokenOrdinal(0_u32),
            source,
            positions,
            buffers: self.buffers,
            builder: self.builder,
        };
        write_numbered(arena, node_handle(root), FieldCode::from(0_u16), &mut state);
    }

    /// Translates drafted control-flow facts into element positions in `self.buffers.flow`.
    pub(in super::super) fn flow(&mut self, flow: &FlowDraft, positions: &NodePositions) {
        self.buffers.flow.blocks.extend_from_slice(&flow.cfg_blocks);
        self.buffers.flow.edges.extend_from_slice(&flow.cfg_edges);
        for drafted in &flow.cfg_steps {
            if let Some(&pos) = positions.0.get(drafted.node.index())
                && pos.0 != NO_INDEX
            {
                self.buffers.flow.steps.push(FlowStepFact {
                    node: Position::from(pos.0),
                    ..drafted.step
                });
            }
        }
        for (&pos, block) in positions.0.iter().zip(&flow.node_blocks) {
            if pos.0 != NO_INDEX {
                self.buffers.flow.members.push(FlowMemberFact {
                    node: Position::from(pos.0),
                    block: *block,
                });
            }
        }
        self.buffers.has_flow = FlowPresence::Present;
    }

    /// Writes parsed regular-expression patterns into `self.builder` and `self.buffers.patterns`.
    pub(in super::super) fn patterns(
        &mut self,
        allocator: &Allocator,
        source: NameText<'_>,
        carriers: &[Carrier],
        text_pool: &TextPool,
    ) {
        if self.wants.patterns == PatternWant::Needed {
            written_numbered_patterns(
                allocator,
                source,
                carriers,
                text_pool,
                self.builder,
                &mut self.buffers.patterns,
            );
        }
    }

    /// Sets syntax acceptance on the file tree.
    pub(in super::super) fn accept(&mut self, acceptance: SyntaxAcceptance) {
        self.builder.set_syntax_acceptance(acceptance);
    }
}

/// Mutable traversal state threaded through `write_numbered` without extra arguments.
struct WriteState<'src, 'pos, 'b, 't, 'buf> {
    /// Count of AST nodes written so far (preorder node index).
    nodes: Position,
    /// Count of tokens written so far.
    tokens: TokenOrdinal,
    /// File source text for token spellings.
    source: NameText<'src>,
    /// Mapping from Oxc semantic `NodeId` index to written tree `Position` (`NO_INDEX` when absent).
    positions: &'pos mut [WrittenNodePosition],
    /// Reusable sibling stacks and decoded token store.
    buffers: &'buf mut WalkBuffers,
    /// Target `FileTreeWriter`.
    builder: &'b mut FileTreeWriter<'t>,
}

/// Writes all linked properties on a node directly into `builder`.
fn write_properties(arena: &FlatArena, mut prop_idx: PropIndex, builder: &mut FileTreeWriter<'_>) {
    let mut float_buf = FloatBuffer::default();
    while prop_idx.0 != NO_INDEX {
        let Some(&prop) = arena
            .properties
            .get(usize::try_from(prop_idx.0).unwrap_or(usize::MAX))
        else {
            break;
        };
        match prop.value {
            PropValue::Static(text) => {
                builder.node_property(prop.id, text);
            }
            PropValue::Offset(offset) => {
                let raw = u32::from(offset);
                let _written = builder.node_property_fmt(prop.id, format_args!("{raw}"));
            }
            PropValue::Float(bits) => {
                let text = DecodedService.binary64_text(bits, &mut float_buf);
                builder.node_property(prop.id, text);
            }
            PropValue::Pooled(range) => {
                builder.node_property(prop.id, pooled_text(&arena.text_pool, range));
            }
        }
        prop_idx = prop.next;
    }
}

/// Writes one leaf handle into `state.builder` and records any decoded spelling.
fn write_leaf(
    arena: &FlatArena,
    leaf_idx: LeafIndex,
    field: FieldCode,
    state: &mut WriteState<'_, '_, '_, '_, '_>,
) {
    let Some(&leaf) = leaf_at(arena, leaf_idx) else {
        return;
    };
    let (start, end) = (Offset::from(leaf.span.start), Offset::from(leaf.span.end));
    if leaf.decoded.0 == NO_INDEX {
        state.tokens = TokenOrdinal(state.tokens.0.saturating_add(1_u32));
        state.builder.token(kind_bits(leaf.kind), field, start, end);
    } else if let Some(&range) = arena
        .decoded_ranges
        .get(usize::try_from(leaf.decoded.0).unwrap_or(usize::MAX))
    {
        let text = pooled_text(&arena.text_pool, range);
        let from =
            Offset::from(u32::try_from(state.buffers.decoded.texts.0.len()).unwrap_or(u32::MAX));
        state.buffers.decoded.texts.0.push_str(<&str>::from(text));
        let to =
            Offset::from(u32::try_from(state.buffers.decoded.texts.0.len()).unwrap_or(u32::MAX));
        state.buffers.decoded.places.push(DecodedEntry {
            token: state.tokens,
            start: from,
            end: to,
        });
        state.tokens = TokenOrdinal(state.tokens.0.saturating_add(1_u32));
        state.builder.token(kind_bits(leaf.kind), field, start, end);
    } else {
        // Out-of-bounds decoded range index is skipped.
    }
}

/// Records optional control-flow node position and regular-expression carrier host for `node_idx`.
fn record_node_metadata(
    arena: &mut FlatArena,
    node_idx: NodeIndex,
    state: &mut WriteState<'_, '_, '_, '_, '_>,
) {
    if let Some(sem_id) = semantic_id_of(arena, node_idx)
        && let Some(pos_slot) = state
            .positions
            .get_mut(usize::try_from(sem_id.0).unwrap_or(usize::MAX))
    {
        *pos_slot = WrittenNodePosition(u32::from(state.nodes));
    }
    if !arena.carrier_nodes.is_empty()
        && let Ok(found) = arena
            .carrier_nodes
            .binary_search_by_key(&node_idx, |entry| entry.node)
        && let Some(&entry) = arena.carrier_nodes.get(found)
        && let Some(carrier) = arena.carriers.get_mut(entry.carrier.0)
    {
        carrier.host = Hosting::At(state.nodes);
    }
}

/// Writes the standard tree into the numbered file tree, reusing flat sibling stacks so zero Vecs are allocated per node.
fn write_numbered(
    arena: &mut FlatArena,
    handle: PieceHandle,
    field: FieldCode,
    state: &mut WriteState<'_, '_, '_, '_, '_>,
) {
    let node_idx = match piece_ref(handle) {
        Some(PieceRef::Leaf(leaf_idx)) => {
            write_leaf(arena, leaf_idx, field, state);
            return;
        }
        Some(PieceRef::Node(node_idx)) => node_idx,
        None => return,
    };
    let Some(&node) = node_at(arena, node_idx) else {
        return;
    };
    let (start, end) = (Offset::from(node.span.start), Offset::from(node.span.end));
    let Kind::Node(holder) = node.kind else {
        state.tokens = TokenOrdinal(state.tokens.0.saturating_add(1_u32));
        state.builder.token(kind_bits(node.kind), field, start, end);
        return;
    };
    record_node_metadata(arena, node_idx, state);
    state.nodes = Position::from(u32::from(state.nodes).saturating_add(1_u32));
    state.builder.enter_node(kind_bits(node.kind), field, start);
    write_properties(arena, node.first_prop, state.builder);

    let piece_base = state.buffers.sibling_pieces.len();
    let mut cur = node.first_child;
    while cur.0 != NO_INDEX {
        state.buffers.sibling_pieces.push(SiblingHandle(cur.0));
        cur = next_sibling(arena, cur);
    }
    if let Some(slice) = state.buffers.sibling_pieces.get_mut(piece_base..) {
        slice.sort_by_key(|&raw| {
            let span = span_of(arena, PieceHandle(raw.0));
            (span.start, std::cmp::Reverse(span.end))
        });
    }
    let child_count = state
        .buffers
        .sibling_pieces
        .len()
        .saturating_sub(piece_base);
    let kind_base = state.buffers.sibling_kinds.len();
    for offset in 0..child_count {
        if let Some(&raw) = state.buffers.sibling_pieces.get(piece_base + offset) {
            let child = kind_and_span_of(arena, PieceHandle(raw.0));
            state.buffers.sibling_kinds.push(child.kind);
            state
                .buffers
                .sibling_starts
                .push(Offset::from(child.span.start));
            state
                .buffers
                .sibling_ends
                .push(Offset::from(child.span.end));
        }
    }
    for at in 0..child_count {
        let role = {
            let family = ChildFamily {
                holder,
                kinds: state
                    .buffers
                    .sibling_kinds
                    .get(kind_base..)
                    .unwrap_or_default(),
                starts: state
                    .buffers
                    .sibling_starts
                    .get(kind_base..)
                    .unwrap_or_default(),
                ends: state
                    .buffers
                    .sibling_ends
                    .get(kind_base..)
                    .unwrap_or_default(),
                source: state.source,
            };
            FieldsService.field_bits(NumberedFieldsService.field_of_child(&family, ChildIndex(at)))
        };
        if let Some(&raw) = state.buffers.sibling_pieces.get(piece_base + at) {
            write_numbered(arena, PieceHandle(raw.0), role, state);
        }
    }
    state.buffers.sibling_kinds.truncate(kind_base);
    state.buffers.sibling_starts.truncate(kind_base);
    state.buffers.sibling_ends.truncate(kind_base);
    state.buffers.sibling_pieces.truncate(piece_base);
    state.builder.leave_node(end);
}
