//! Writes the finished Oxc projection into the engine's numbered `FileTreeWriter`, reusing flat sibling stacks.

use super::super::patterns::service::written_numbered_patterns;
use super::super::types::{Carrier, Carries, FlowDraft, Hosting, NodePositions, OxcPiece, Text};
use crate::domain::fields::interface::Fields as _;
use crate::domain::fields::service::FieldsService;
use crate::domain::fields::types::{ChildFamily, ChildIndex};
use crate::domain::file_view::types::{DecodedEntry, TokenOrdinal};
use crate::domain::numbered_fields::interface::NumberedFields as _;
use crate::domain::numbered_fields::service::NumberedFieldsService;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::types::{FlowPresence, FlowWant, PatternWant, WalkBuffers, Wants};
use oxc_allocator::Allocator;
use oxc_semantic::Scoping;
use ryo_language::{
    FieldCode, FileTreeWriter, FlowMemberFact, FlowStepFact, NameText, Offset, Position,
    SyntaxAcceptance, TreeWrite as _,
};

/// Writes the projected Oxc tree, control flow, patterns, and diagnostics into `FileTreeWriter` and `WalkBuffers`.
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

    /// Records a syntax or semantic diagnostic on the file tree.
    pub(in super::super) fn diagnose(&mut self, message: NameText<'_>, start: Offset, end: Offset) {
        self.builder.diagnose(start, end, message);
    }

    /// Writes the projected `OxcPiece` tree into `self.builder` using reusable sibling stacks.
    pub(in super::super) fn tree<'a>(
        &mut self,
        root: &mut OxcPiece<'a>,
        carriers: &mut [Carrier<'a>],
        positions: &mut [Option<Position>],
        source: NameText<'a>,
    ) {
        let mut state = WriteState {
            nodes: Position::from(0_u32),
            tokens: TokenOrdinal(0_u32),
            source,
            positions,
            carriers,
            buffers: self.buffers,
            builder: self.builder,
        };
        write_numbered(root, FieldCode::from(0_u16), &mut state);
    }

    /// Translates drafted control-flow facts into element positions in `self.buffers.flow`.
    pub(in super::super) fn flow(&mut self, flow: &FlowDraft, positions: &NodePositions) {
        self.buffers.flow.blocks.extend_from_slice(&flow.cfg_blocks);
        self.buffers.flow.edges.extend_from_slice(&flow.cfg_edges);
        for drafted in &flow.cfg_steps {
            if let Some(node) = positions.0.get(drafted.node.index()).copied().flatten() {
                self.buffers.flow.steps.push(FlowStepFact {
                    node,
                    ..drafted.step
                });
            }
        }
        for (position, block) in positions.0.iter().zip(&flow.node_blocks) {
            if let Some(node) = *position {
                self.buffers.flow.members.push(FlowMemberFact {
                    node,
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
        carriers: &[Carrier<'_>],
        scoping: &Scoping,
    ) {
        if self.wants.patterns == PatternWant::Needed {
            written_numbered_patterns(
                allocator,
                source,
                carriers,
                scoping,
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
struct WriteState<'src, 'pos, 'car, 'b, 't, 'buf> {
    /// Count of AST nodes written so far (preorder node index).
    nodes: Position,
    /// Count of tokens written so far.
    tokens: TokenOrdinal,
    /// File source text for token spellings.
    source: NameText<'src>,
    /// Mapping from Oxc semantic `NodeId` index to written tree `Position`.
    positions: &'pos mut [Option<Position>],
    /// Pattern carriers updated with their written host `Position`.
    carriers: &'car mut [Carrier<'src>],
    /// Reusable sibling stacks and decoded token store.
    buffers: &'buf mut WalkBuffers,
    /// Target `FileTreeWriter`.
    builder: &'b mut FileTreeWriter<'t>,
}

/// Writes the standard tree into the numbered file tree, reusing flat sibling stacks so zero Vecs are allocated per node.
fn write_numbered(
    node: &mut OxcPiece<'_>,
    field: FieldCode,
    state: &mut WriteState<'_, '_, '_, '_, '_, '_>,
) {
    if let Some(id) = node.node
        && let Some(position) = state.positions.get_mut(id.index())
        && matches!(node.kind, Kind::Node(_))
    {
        *position = Some(state.nodes);
    }
    node.children
        .sort_by_key(|child| (child.span.start, std::cmp::Reverse(child.span.end)));
    let (start, end) = (Offset::from(node.span.start), Offset::from(node.span.end));
    match node.kind {
        Kind::Node(holder) => {
            if let Carries::Pattern(index) = node.carries
                && let Some(carrier) = state.carriers.get_mut(index.0)
            {
                carrier.host = Hosting::At(state.nodes);
            }
            state.nodes = Position::from(u32::from(state.nodes).saturating_add(1));
            state.builder.enter_node(kind_bits(node.kind), field, start);
            for property in &node.properties {
                state.builder.node_property(property.id, property.value);
            }
            let base = state.buffers.sibling_kinds.len();
            for child in &node.children {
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
            let child_count = node.children.len();
            for at in 0..child_count {
                let role = {
                    let family = ChildFamily {
                        holder,
                        kinds: state.buffers.sibling_kinds.get(base..).unwrap_or_default(),
                        starts: state.buffers.sibling_starts.get(base..).unwrap_or_default(),
                        ends: state.buffers.sibling_ends.get(base..).unwrap_or_default(),
                        source: state.source,
                    };
                    FieldsService
                        .field_bits(NumberedFieldsService.field_of_child(&family, ChildIndex(at)))
                };
                if let Some(child) = node.children.get_mut(at) {
                    write_numbered(child, role, state);
                }
            }
            state.buffers.sibling_kinds.truncate(base);
            state.buffers.sibling_starts.truncate(base);
            state.buffers.sibling_ends.truncate(base);
            state.builder.leave_node(end);
        }
        Kind::Token(_) | Kind::Extra(_) | Kind::Pattern(_) => match &node.text {
            Text::Source => {
                state.tokens = TokenOrdinal(state.tokens.0.saturating_add(1));
                state.builder.token(kind_bits(node.kind), field, start, end);
            }
            Text::Decoded(text) => {
                let from = Offset::from(
                    u32::try_from(state.buffers.decoded.texts.0.len()).unwrap_or(u32::MAX),
                );
                state.buffers.decoded.texts.0.push_str(<&str>::from(*text));
                let to = Offset::from(
                    u32::try_from(state.buffers.decoded.texts.0.len()).unwrap_or(u32::MAX),
                );
                state.buffers.decoded.places.push(DecodedEntry {
                    token: state.tokens,
                    start: from,
                    end: to,
                });
                state.tokens = TokenOrdinal(state.tokens.0.saturating_add(1));
                state.builder.token(kind_bits(node.kind), field, start, end);
            }
        },
    }
}
