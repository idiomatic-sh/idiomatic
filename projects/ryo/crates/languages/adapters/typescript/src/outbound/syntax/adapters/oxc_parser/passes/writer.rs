//! Writes the finished flat Oxc syntax projection into the engine's numbered tree,
//! reusing flat sibling stacks.
use super::super::constants::NO_INDEX;
use super::super::types::{
    FlatArena, LeafIndex, NodeIndex, PieceHandle, PieceRef, PropIndex, PropValue,
};
use super::SyntaxOxcWriterReader;
use super::arena;
use crate::domain::fields::types::{ChildFamily, ChildIndex};
use crate::domain::file_view::types::{DecodedEntry, SiblingHandle, TokenOrdinal};
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::FieldCode;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::FloatBuffer;
use std::cmp::Reverse;

impl<I, T, R, D, Tree: TreeRead> SyntaxOxcWriterReader<'_, I, T, R, D, Tree> {
    /// Clear all per-file numbering staging while retaining allocations.
    pub(in super::super) fn clear(&mut self) {
        let buffers = &mut *self.buffers;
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
    }
    /// Records a syntax diagnostic on the file tree.
    pub(in super::super) fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.builder.diagnose(start, end, message);
    }

    /// Provides mutable access to the reusable cursor and ancestor-stack buffers during leaf attachment.
    pub(in super::super) fn leaf_scratches(
        &mut self,
    ) -> (&mut Vec<SiblingHandle>, &mut Vec<SiblingHandle>) {
        (
            &mut self.buffers.sibling_pieces,
            &mut self.buffers.open_nodes,
        )
    }

    /// Sets syntax acceptance on the file tree.
    pub(in super::super) fn accept(&mut self, acceptance: SyntaxAcceptance) {
        self.builder.set_syntax_acceptance(acceptance);
    }
}

impl<I, T, R: NumberedFieldsServicePort, D: Decoded, Tree: TreeRead>
    SyntaxOxcWriterReader<'_, I, T, R, D, Tree>
{
    /// Writes all linked properties on a node directly into `builder`.
    fn write_properties(&mut self, arena: &FlatArena, mut prop_idx: PropIndex) {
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
                    let mut float_buf = FloatBuffer::default();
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
    fn write_leaf(
        &mut self,
        arena: &FlatArena,
        leaf_idx: LeafIndex,
        field: FieldCode,
        tokens: &mut TokenOrdinal,
    ) {
        let Some(&leaf) = arena::leaf_at(arena, leaf_idx) else {
            return;
        };
        let (start, end) = (Offset::from(leaf.span.start), Offset::from(leaf.span.end));
        if leaf.decoded.0 == NO_INDEX {
            *tokens = TokenOrdinal(tokens.0.saturating_add(1_u32));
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
                token: *tokens,
                start: from,
                end: to,
            });
            *tokens = TokenOrdinal(tokens.0.saturating_add(1_u32));
            self.builder
                .token(syntax_types::kind_bits(leaf.kind), field, start, end);
        } else {
            // Out-of-bounds decoded range index is skipped.
        }
    }

    /// Collects `first_child` and its siblings into `sibling_pieces`, sorting only when out of
    /// `(start, Reverse(end))` order, and populates the parallel kind/span stacks.
    fn stage_children(&mut self, arena: &FlatArena, first_child: PieceHandle) -> (usize, usize) {
        let piece_base = self.buffers.sibling_pieces.len();
        let mut cur = first_child;
        let mut prev_key = (0_u32, Reverse(u32::MAX));
        let mut sorted = true;
        while cur.0 != NO_INDEX {
            let span = arena::span_of(arena, cur);
            let key = (span.start, Reverse(span.end));
            if self.buffers.sibling_pieces.len() > piece_base && key < prev_key {
                sorted = false;
            }
            prev_key = key;
            self.buffers.sibling_pieces.push(SiblingHandle(cur.0));
            cur = arena::next_sibling(arena, cur);
        }
        let child_count = self.buffers.sibling_pieces.len().saturating_sub(piece_base);
        if !sorted && let Some(slice) = self.buffers.sibling_pieces.get_mut(piece_base..) {
            if child_count == 2_usize {
                slice.swap(0_usize, 1_usize);
            } else {
                slice.sort_by_key(|&raw| {
                    let span = arena::span_of(arena, PieceHandle(raw.0));
                    (span.start, Reverse(span.end))
                });
            }
        }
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
        (piece_base, kind_base)
    }

    /// Writes the standard tree into the numbered file tree, reusing flat sibling stacks so zero Vecs are allocated per node.
    fn write_numbered(
        &mut self,
        arena: &FlatArena,
        handle: PieceHandle,
        field: FieldCode,
        source: NameText<'_>,
        tokens: &mut TokenOrdinal,
    ) {
        let node_idx = match arena::piece_ref(handle) {
            Some(PieceRef::Leaf(leaf_idx)) => {
                self.write_leaf(arena, leaf_idx, field, tokens);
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
            *tokens = TokenOrdinal(tokens.0.saturating_add(1_u32));
            self.builder
                .token(syntax_types::kind_bits(node.kind), field, start, end);
            return;
        };
        self.builder
            .enter_node(syntax_types::kind_bits(node.kind), field, start);
        if node.first_prop.0 != NO_INDEX {
            self.write_properties(arena, node.first_prop);
        }
        if node.first_child.0 == NO_INDEX {
            self.builder.leave_node(end);
            return;
        }
        let (piece_base, kind_base) = self.stage_children(arena, node.first_child);
        let child_count = self.buffers.sibling_pieces.len().saturating_sub(piece_base);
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
                    source,
                };
                FieldCode::from(self.roles.field_of_child(&family, ChildIndex(at)))
            };
            if let Some(&raw) = self.buffers.sibling_pieces.get(piece_base + at) {
                let child_handle = PieceHandle(raw.0);
                match arena::piece_ref(child_handle) {
                    Some(PieceRef::Leaf(leaf_idx)) => {
                        self.write_leaf(arena, leaf_idx, role, tokens);
                    }
                    Some(PieceRef::Node(_)) => {
                        self.write_numbered(arena, child_handle, role, source, tokens);
                    }
                    None => {}
                }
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
pub(in super::super) trait TreeProjectionServicePort {
    /// Publish one projected syntax tree with all grammar roles.
    fn write_tree(&mut self, arena: &FlatArena, root: NodeIndex, source: NameText<'_>);
}

impl<I: Instruments, T, R, Tree: TreeRead, D: Decoded> TreeProjectionServicePort
    for SyntaxOxcWriterReader<'_, I, T, R, D, Tree>
where
    R: NumberedFieldsServicePort<Instruments = I>,
{
    fn write_tree(&mut self, arena: &FlatArena, root: NodeIndex, source: NameText<'_>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxOxcWriterReader.write_tree)
        )));
        let mut tokens = TokenOrdinal(0_u32);
        self.write_numbered(
            arena,
            arena::node_handle(root),
            FieldCode::from(0_u16),
            source,
            &mut tokens,
        );
        self.instruments.leave(mark, &[]);
    }
}
