//! Writes the finished flat Oxc syntax projection into the engine's numbered `FileTreeWriter`,
//! reusing flat sibling stacks.

use super::super::arena::service::{
    kind_and_span_of, leaf_at, next_sibling, node_at, node_handle, piece_ref, pooled_text, span_of,
};
use super::super::constants::NO_INDEX;
use super::super::types::OxcPasses;
use super::super::types::{
    FlatArena, LeafIndex, NodeIndex, PieceHandle, PieceRef, PropIndex, PropValue, ScratchHandles,
};
use crate::domain::fields::interface::Fields;
use crate::domain::fields::types::{ChildFamily, ChildIndex};
use crate::domain::file_view::types::{DecodedEntry, TokenOrdinal};
use crate::domain::numbered_fields::interface::NumberedFields;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::types::{SiblingHandle, WalkBuffers};
use ryo_language::{
    Decoded, FieldCode, FileTreeWriter, FloatBuffer, NameText, Offset, SyntaxAcceptance,
    TreeWrite as _,
};

/// Writes the projected flat Oxc syntax tree and parser diagnostics into `FileTreeWriter` and `WalkBuffers`.
pub(in super::super) struct NumberedWriter<'b, 't, 'buf, I> {
    /// The file tree writer for the current file.
    builder: &'b mut FileTreeWriter<'t, I>,
    /// Reusable per-worker scratch buffers.
    buffers: &'buf mut WalkBuffers,
}

impl<'b, 't, 'buf, I: ryo_language::Instruments> NumberedWriter<'b, 't, 'buf, I> {
    /// Creates a numbered writer over `builder` and clears `buffers` while retaining capacities.
    pub(in super::super) fn new(
        builder: &'b mut FileTreeWriter<'t, I>,
        buffers: &'buf mut WalkBuffers,
    ) -> Self {
        buffers.semantics.references.clear();
        buffers.semantics.redeclarations.clear();
        buffers.semantics.diagnostics.clear();
        buffers.flow.blocks.clear();
        buffers.flow.edges.clear();
        buffers.flow.steps.clear();
        buffers.flow.members.clear();
        buffers.patterns.carriers.clear();
        buffers.patterns.elements.clear();
        buffers.decoded.texts.0.clear();
        buffers.decoded.places.clear();
        buffers.sibling_pieces.clear();
        buffers.open_nodes.clear();
        buffers.sibling_kinds.clear();
        buffers.sibling_starts.clear();
        buffers.sibling_ends.clear();
        Self { builder, buffers }
    }

    /// Records a syntax diagnostic on the file tree.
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

    /// Sets syntax acceptance on the file tree.
    pub(in super::super) fn accept(&mut self, acceptance: SyntaxAcceptance) {
        self.builder.set_syntax_acceptance(acceptance);
    }
}

/// Mutable traversal state threaded through `write_numbered` without extra arguments.
struct WriteState<'src, 'b, 't, 'buf, I> {
    /// Count of tokens written so far.
    tokens: TokenOrdinal,
    /// File source text for token spellings.
    source: NameText<'src>,
    /// Reusable sibling stacks and decoded token store.
    buffers: &'buf mut WalkBuffers,
    /// Target `FileTreeWriter`.
    builder: &'b mut FileTreeWriter<'t, I>,
}

/// Writes one leaf handle into `state.builder` and records any decoded spelling.
fn write_leaf(
    arena: &FlatArena,
    leaf_idx: LeafIndex,
    field: FieldCode,
    state: &mut WriteState<'_, '_, '_, '_, impl ryo_language::Instruments>,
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

impl<I: ryo_language::Instruments, F: Fields, N: NumberedFields, D: Decoded, T>
    OxcPasses<I, F, N, D, T>
{
    /// Writes all linked properties on a node directly into `builder`.
    fn write_properties(
        &self,
        arena: &FlatArena,
        mut prop_idx: PropIndex,
        builder: &mut FileTreeWriter<'_, impl ryo_language::Instruments>,
    ) {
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
                PropValue::Float(bits) => {
                    let text = self.decoded.binary64_text(bits, &mut float_buf);
                    builder.node_property(prop.id, text);
                }
                PropValue::Pooled(range) => {
                    builder.node_property(prop.id, pooled_text(&arena.text_pool, range));
                }
            }
            prop_idx = prop.next;
        }
    }

    /// Writes the standard tree into the numbered file tree, reusing flat sibling stacks so zero Vecs are allocated per node.
    fn write_numbered(
        &self,
        arena: &FlatArena,
        handle: PieceHandle,
        field: FieldCode,
        state: &mut WriteState<'_, '_, '_, '_, impl ryo_language::Instruments>,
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
        state.builder.enter_node(kind_bits(node.kind), field, start);
        self.write_properties(arena, node.first_prop, state.builder);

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
                self.fields
                    .field_bits(self.roles.field_of_child(&family, ChildIndex(at)))
            };
            if let Some(&raw) = state.buffers.sibling_pieces.get(piece_base + at) {
                self.write_numbered(arena, PieceHandle(raw.0), role, state);
            }
        }
        state.buffers.sibling_kinds.truncate(kind_base);
        state.buffers.sibling_starts.truncate(kind_base);
        state.buffers.sibling_ends.truncate(kind_base);
        state.buffers.sibling_pieces.truncate(piece_base);
        state.builder.leave_node(end);
    }
}

/// The Oxc adapter's writer pass over one file.
pub(in super::super) trait TreeProjection {
    /// Publish one projected syntax tree with all grammar roles.
    fn write_tree(
        &self,
        out: &mut NumberedWriter<'_, '_, '_, impl ryo_language::Instruments>,
        arena: &FlatArena,
        root: NodeIndex,
        source: NameText<'_>,
    );
}

impl<I: ryo_language::Instruments, F: Fields, N: NumberedFields, D: Decoded, T> TreeProjection
    for OxcPasses<I, F, N, D, T>
{
    fn write_tree(
        &self,
        out: &mut NumberedWriter<'_, '_, '_, impl ryo_language::Instruments>,
        arena: &FlatArena,
        root: NodeIndex,
        source: NameText<'_>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(OxcPasses.write_tree)
            )));
        let mut state = WriteState {
            tokens: TokenOrdinal(0_u32),
            source,
            buffers: out.buffers,
            builder: out.builder,
        };
        self.write_numbered(arena, node_handle(root), FieldCode::from(0_u16), &mut state);
        self.instruments.leave(mark, &[]);
    }
}
