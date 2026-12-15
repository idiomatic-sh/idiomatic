//! Writes the finished flat Oxc syntax projection into the engine's numbered tree,
//! reusing flat sibling stacks.
use super::super::arena::service as arena;
use super::super::constants::NO_INDEX;
use super::super::types::{
    FlatArena, LeafIndex, NodeIndex, OxcPasses, PieceHandle, PieceRef, PropIndex, PropValue,
    ScratchHandles,
};
use crate::domain::fields::types::{ChildFamily, ChildIndex};
use crate::domain::file_view::types::{DecodedEntry, SiblingHandle, TokenOrdinal, WalkBuffers};
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    Decoded, FieldCode, FloatBuffer, Instruments, NameText, Offset, PointName, SyntaxAcceptance,
    TreeRead,
};
use std::cmp::Reverse;

/// Writes the projected flat Oxc syntax tree and parser diagnostics into the tree writer and `WalkBuffers`.
pub(in super::super) struct NumberedWriter<'b, 'buf, Tree> {
    /// The file tree writer for the current file.
    builder: &'b mut Tree,
    /// Reusable per-worker scratch buffers.
    buffers: &'buf mut WalkBuffers,
}

impl<'b, 'buf, Tree: TreeRead> NumberedWriter<'b, 'buf, Tree> {
    /// Creates a numbered writer over `builder` and clears `buffers` while retaining capacities.
    pub(in super::super) fn new(builder: &'b mut Tree, buffers: &'buf mut WalkBuffers) -> Self {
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
struct WriteState<'src, 'b, 'buf, F, Tree, D> {
    /// Number formatter chosen for the current worker.
    decoder: &'buf D,
    /// Field classifier for this file.
    roles: &'buf F,
    /// Count of tokens written so far.
    tokens: TokenOrdinal,
    /// File source text for token spellings.
    source: NameText<'src>,
    /// Reusable sibling stacks and decoded token store.
    buffers: &'buf mut WalkBuffers,
    /// Borrowed tree writer.
    builder: &'b mut Tree,
}

impl<F: NumberedFieldsServicePort, Tree: TreeRead, D: Decoded> WriteState<'_, '_, '_, F, Tree, D> {
    /// Writes all linked properties on a node directly into `builder`.
    fn write_properties(&mut self, arena: &FlatArena, mut prop_idx: PropIndex) {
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
                    self.builder.node_property(prop.id, text);
                }
                PropValue::Float(bits) => {
                    let text = self.decoder.binary64_text(bits, &mut float_buf);
                    self.builder.node_property(prop.id, text);
                }
                PropValue::Pooled(range) => {
                    self.builder
                        .node_property(prop.id, arena::pooled_text(&arena.text_pool, range));
                }
            }
            prop_idx = prop.next;
        }
    }

    /// Writes one leaf handle into `self.builder` and records any decoded spelling.
    fn write_leaf(&mut self, arena: &FlatArena, leaf_idx: LeafIndex, field: FieldCode) {
        let Some(&leaf) = arena::leaf_at(arena, leaf_idx) else {
            return;
        };
        let (start, end) = (Offset::from(leaf.span.start), Offset::from(leaf.span.end));
        if leaf.decoded.0 == NO_INDEX {
            self.tokens = TokenOrdinal(self.tokens.0.saturating_add(1_u32));
            self.builder
                .token(syntax_types::kind_bits(leaf.kind), field, start, end);
        } else if let Some(&range) = arena
            .decoded_ranges
            .get(usize::try_from(leaf.decoded.0).unwrap_or(usize::MAX))
        {
            let text = arena::pooled_text(&arena.text_pool, range);
            let from =
                Offset::from(u32::try_from(self.buffers.decoded.texts.0.len()).unwrap_or(u32::MAX));
            self.buffers.decoded.texts.0.push_str(<&str>::from(text));
            let to =
                Offset::from(u32::try_from(self.buffers.decoded.texts.0.len()).unwrap_or(u32::MAX));
            self.buffers.decoded.places.push(DecodedEntry {
                token: self.tokens,
                start: from,
                end: to,
            });
            self.tokens = TokenOrdinal(self.tokens.0.saturating_add(1_u32));
            self.builder
                .token(syntax_types::kind_bits(leaf.kind), field, start, end);
        } else {
            // Out-of-bounds decoded range index is skipped.
        }
    }

    /// Writes the standard tree into the numbered file tree, reusing flat sibling stacks so zero Vecs are allocated per node.
    fn write_numbered(&mut self, arena: &FlatArena, handle: PieceHandle, field: FieldCode) {
        let node_idx = match arena::piece_ref(handle) {
            Some(PieceRef::Leaf(leaf_idx)) => {
                self.write_leaf(arena, leaf_idx, field);
                return;
            }
            Some(PieceRef::Node(node_idx)) => node_idx,
            None => return,
        };
        let Some(&node) = arena::node_at(arena, node_idx) else {
            return;
        };
        let (start, end) = (Offset::from(node.span.start), Offset::from(node.span.end));
        let Kind::Node(holder) = node.kind else {
            self.tokens = TokenOrdinal(self.tokens.0.saturating_add(1_u32));
            self.builder
                .token(syntax_types::kind_bits(node.kind), field, start, end);
            return;
        };
        self.builder
            .enter_node(syntax_types::kind_bits(node.kind), field, start);
        self.write_properties(arena, node.first_prop);

        let piece_base = self.buffers.sibling_pieces.len();
        let mut cur = node.first_child;
        while cur.0 != NO_INDEX {
            self.buffers.sibling_pieces.push(SiblingHandle(cur.0));
            cur = arena::next_sibling(arena, cur);
        }
        if let Some(slice) = self.buffers.sibling_pieces.get_mut(piece_base..) {
            slice.sort_by_key(|&raw| {
                let span = arena::span_of(arena, PieceHandle(raw.0));
                (span.start, Reverse(span.end))
            });
        }
        let child_count = self.buffers.sibling_pieces.len().saturating_sub(piece_base);
        let kind_base = self.buffers.sibling_kinds.len();
        for offset in 0..child_count {
            if let Some(&raw) = self.buffers.sibling_pieces.get(piece_base + offset) {
                let child = arena::kind_and_span_of(arena, PieceHandle(raw.0));
                self.buffers.sibling_kinds.push(child.kind);
                self.buffers
                    .sibling_starts
                    .push(Offset::from(child.span.start));
                self.buffers.sibling_ends.push(Offset::from(child.span.end));
            }
        }
        for at in 0..child_count {
            let role = {
                let family = ChildFamily {
                    holder,
                    kinds: self
                        .buffers
                        .sibling_kinds
                        .get(kind_base..)
                        .unwrap_or_default(),
                    starts: self
                        .buffers
                        .sibling_starts
                        .get(kind_base..)
                        .unwrap_or_default(),
                    ends: self
                        .buffers
                        .sibling_ends
                        .get(kind_base..)
                        .unwrap_or_default(),
                    source: self.source,
                };
                FieldCode::from(self.roles.field_of_child(&family, ChildIndex(at)))
            };
            if let Some(&raw) = self.buffers.sibling_pieces.get(piece_base + at) {
                self.write_numbered(arena, PieceHandle(raw.0), role);
            }
        }
        self.buffers.sibling_kinds.truncate(kind_base);
        self.buffers.sibling_starts.truncate(kind_base);
        self.buffers.sibling_ends.truncate(kind_base);
        self.buffers.sibling_pieces.truncate(piece_base);
        self.builder.leave_node(end);
    }
}

/// The Oxc adapter's writer pass over one file.
pub(in super::super) trait TreeProjection {
    /// Publish one projected syntax tree with all grammar roles.
    fn write_tree(
        &self,
        out: &mut NumberedWriter<'_, '_, impl TreeRead>,
        arena: &FlatArena,
        root: NodeIndex,
        source: NameText<'_>,
    );
}

impl<I: Instruments, R, D: Decoded> TreeProjection for OxcPasses<I, R, D>
where
    R: NumberedFieldsServicePort<Instruments = I>,
{
    fn write_tree(
        &self,
        out: &mut NumberedWriter<'_, '_, impl TreeRead>,
        arena: &FlatArena,
        root: NodeIndex,
        source: NameText<'_>,
    ) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(OxcPasses.write_tree)
        )));
        let mut state = WriteState {
            decoder: &self.decoder,
            tokens: TokenOrdinal(0_u32),
            roles: &self.roles,
            source,
            buffers: out.buffers,
            builder: out.builder,
        };
        state.write_numbered(arena, arena::node_handle(root), FieldCode::from(0_u16));
        self.instruments.leave(mark, &[]);
    }
}
