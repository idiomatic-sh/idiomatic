//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `pulldown-cmark`.

use super::constants::{BOM, PROVIDER_IDENTITY, WALK_STACK_INIT_CAP};
use super::passes::facts::BorrowedMdFact;
use super::passes::{arena, comments, facts, parse, token_sink, tokens};
use super::schemas;
use super::types::{
    FrameLeave, LazyMdTokens, MarkdownPoint, MdNode, MdNodeRecord, MdSlice, MdSource, MdStorage,
    MdTreeInput, NodeLink, SingleFieldMatch, SourceLen, StructuralDepth, VerbatimSpan, WalkFrame,
};
use crate::domain::syntax::types::{self as syntax_types, Kind, MarkdownFileRecognition};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    MaskAvailability,
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    KindMask, NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag,
    ScopedDirectiveList, SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList,
    TokenKindMasks, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};

/// Local read-only syntax-tree view factory bound to one Markdown session.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed Markdown document.
    type View<'tree>: SyntaxTreeServicePort
    where
        'a: 'tree;

    /// Construct a borrowed read-only syntax-tree view over the arena.
    fn view<'tree>(
        &self,
        storage: &'tree MdStorage,
        source: MdSource<'tree>,
        bom: Offset,
        absent_nodes: KindMask,
    ) -> Self::View<'tree>
    where
        'a: 'tree;
}

/// Markdown syntax-tree outbound adapter backed by `pulldown-cmark`.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreePulldownTreeAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I: Instruments> SyntaxTreePulldownTreeAdapter<I> {
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreePulldownTreeAdapter<I> {
    type Storage = MdStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(MarkdownPoint::Storage.into(), arena::empty_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(MarkdownPoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments
            .measure(MarkdownPoint::ProviderIdentity.into(), || {
                NameText::from(PROVIDER_IDENTITY)
            })
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = MdSessionService<'a, I, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable `MdStorage`.
pub(super) struct MdSessionService<'a, I, C> {
    /// Owning adapter carrying instruments.
    adapter: &'a SyntaxTreePulldownTreeAdapter<I>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local parse arena.
    storage: &'a mut MdStorage,
}

impl<'a, I, C> SyntaxTreeViewServicePort<'a> for MdSessionService<'a, I, C>
where
    I: Instruments,
{
    type View<'tree>
        = MdTreeService<'tree, I>
    where
        'a: 'tree;

    #[inline]
    fn view<'tree>(
        &self,
        storage: &'tree MdStorage,
        source: MdSource<'tree>,
        bom: Offset,
        absent_nodes: KindMask,
    ) -> Self::View<'tree>
    where
        'a: 'tree,
    {
        Self::View::from(MdTreeInput {
            nodes: &storage.nodes,
            verbatim_spans: &storage.verbatim_spans,
            text_buf: MdSlice(storage.text_buf.0.as_str()),
            source,
            bom,
            absent_nodes,
            instruments: &self.adapter.instruments,
        })
    }
}

impl<'a, I, C>
    From<(
        &'a SyntaxTreePulldownTreeAdapter<I>,
        TreeSessionContext<'a, C, MdStorage>,
    )> for MdSessionService<'a, I, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreePulldownTreeAdapter<I>,
            TreeSessionContext<'a, C, MdStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

impl<I, C> SyntaxTreeSessionServicePort for MdSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if MarkdownFileRecognition::from(file) == MarkdownFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let Ok(full_text) = str::from_utf8(source.into()) else {
            return Err(WalkError::Rejected);
        };
        let full_len = schemas::validate_source_len(full_text.len())?;
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let Ok(bom_len) = u32::try_from(full_text.len() - body_text.len()) else {
            return Err(WalkError::Library);
        };
        let bom = Offset::from(bom_len);

        parse::reset_storage(self.storage);
        let mark = self.adapter.instruments.enter(MarkdownPoint::Parse.into());
        let absent_nodes =
            parse::parse_document(self.storage, MdSource(body_text), SourceLen(full_len), bom);
        self.adapter.instruments.leave(mark, &[]);

        let walk_result = {
            let view = self.view(self.storage, MdSource(body_text), bom, absent_nodes);
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        parse::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only `SyntaxTreeServicePort` view over one parsed Markdown arena.
pub(super) struct MdTreeService<'a, I> {
    /// Borrowed flat preorder node records.
    nodes: &'a [MdNodeRecord],
    /// Borrowed verbatim block spans for lazy blank-line filtering.
    verbatim_spans: &'a [VerbatimSpan],
    /// Borrowed interned fact text buffer.
    text_buf: MdSlice<'a>,
    /// Borrowed UTF-8 Markdown source text after optional BOM.
    source: MdSource<'a>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Exact bitset of AST production kinds absent from this file.
    absent_nodes: KindMask,
    /// Exclusive worker instrumentation kit.
    instruments: &'a I,
    /// Lazily materialized per-node direct lexical tokens and token-kind bitset.
    lazy_tokens: OnceCell<LazyMdTokens>,
    /// Lazily materialized HTML comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
}

impl<'a, I> From<MdTreeInput<'a, I>> for MdTreeService<'a, I> {
    fn from(input: MdTreeInput<'a, I>) -> Self {
        Self {
            nodes: input.nodes,
            verbatim_spans: input.verbatim_spans,
            text_buf: input.text_buf,
            source: input.source,
            bom: input.bom,
            absent_nodes: input.absent_nodes,
            instruments: input.instruments,
            lazy_tokens: OnceCell::new(),
            comments: OnceCell::new(),
        }
    }
}

/// Lookup outcome for one `MdNode` inside `MdTreeService::nodes`.
enum ArenaSlot<'a> {
    /// Node index is out of bounds.
    Missing,
    /// Valid arena record reference.
    Found(&'a MdNodeRecord),
}

/// Build `NodeFacts` from one arena record.
#[inline]
fn record_facts(record: &MdNodeRecord) -> NodeFacts {
    let tag = match record.operator {
        NodeOperator::Absent => OperatorTag::Absent,
        NodeOperator::Present { kind, .. } => OperatorTag::Kind(kind),
    };
    NodeFacts {
        kind: syntax_types::kind_bits(Kind::Node(record.kind)),
        field: record.field,
        tag,
        span: record.span,
    }
}

impl<I: Instruments> MdTreeService<'_, I> {
    /// Fetch the node record for `node` by index.
    #[inline]
    fn record(&self, node: MdNode) -> ArenaSlot<'_> {
        match self.nodes.get(schemas::u32_to_usize(node.0)) {
            Some(rec) => ArenaSlot::Found(rec),
            None => ArenaSlot::Missing,
        }
    }

    /// Lazily materialize per-node direct lexical tokens and token-kind bitset on first query.
    fn lazy_tokens(&self) -> &LazyMdTokens {
        self.lazy_tokens.get_or_init(|| {
            self.instruments.measure(MarkdownPoint::Tokens.into(), || {
                tokens::collect_tokens(self.nodes, self.verbatim_spans, self.source, self.bom)
            })
        })
    }
}

/// Bound zero-allocation preorder traversal session over `MdTreeService`.
pub(crate) struct MdPreorderWalkService<'a, T, V> {
    /// Borrowed Markdown syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for MdPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

/// Closed action after invoking `enter` or `enter_ancestor` on a markdown node.
enum MdEnterStep {
    /// Descend into the node's children with updated structural depth and leave action.
    Descend {
        /// Balanced leave callback to invoke on exit.
        leave: FrameLeave,
        /// Updated structural-only ancestor nesting depth.
        depth: StructuralDepth,
    },
    /// Skip all descendants of this node.
    Skip,
}

/// Convert `WalkDecision` into a closed `MdEnterStep` without mutating caller state in place.
#[inline]
fn md_decision_step(
    decision: WalkDecision,
    node: MdNode,
    structural_only_depth: StructuralDepth,
) -> MdEnterStep {
    match decision {
        WalkDecision::Descend => MdEnterStep::Descend {
            leave: FrameLeave::Leave(node),
            depth: structural_only_depth,
        },
        WalkDecision::DescendStructuralOnly => MdEnterStep::Descend {
            leave: FrameLeave::LeaveStructural(node),
            depth: StructuralDepth(structural_only_depth.0.saturating_add(1_usize)),
        },
        WalkDecision::SkipSubtree => MdEnterStep::Skip,
    }
}

impl<I, V> PreorderWalkServicePort for MdPreorderWalkService<'_, MdTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<MdNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let ArenaSlot::Found(root_rec) = self.tree.record(root) else {
            return Ok(());
        };
        let root_bits = syntax_types::kind_bits(Kind::Node(root_rec.kind));
        let mut structural_only_depth = StructuralDepth(0_usize);
        let root_interest = self.visitor.interest(root_bits);
        let root_leave = match root_interest {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => FrameLeave::None,
            NodeInterest::AncestorsOnly if root_rec.first_child == NodeLink::None => return Ok(()),
            NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                let decision = if root_interest == NodeInterest::AncestorsOnly {
                    self.visitor.enter_ancestor(root, root_bits)?
                } else {
                    self.visitor.enter(root, record_facts(root_rec))?
                };
                let MdEnterStep::Descend { leave, depth } =
                    md_decision_step(decision, root, structural_only_depth)
                else {
                    return Ok(());
                };
                structural_only_depth = depth;
                leave
            }
        };

        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        stack.push(WalkFrame {
            next: root_rec.first_child,
            leave: root_leave,
        });

        while let Some(top) = stack.last_mut() {
            let current = match top.next {
                NodeLink::None => {
                    if let Some(frame) = stack.pop() {
                        match frame.leave {
                            FrameLeave::None => {}
                            FrameLeave::Leave(leaving) => self.visitor.leave(leaving),
                            FrameLeave::LeaveStructural(leaving) => {
                                structural_only_depth.0 =
                                    structural_only_depth.0.saturating_sub(1_usize);
                                self.visitor.leave(leaving);
                            }
                        }
                    }
                    continue;
                }
                NodeLink::Node(node) => node,
            };
            let ArenaSlot::Found(rec) = self.tree.record(current) else {
                top.next = NodeLink::None;
                continue;
            };
            top.next = rec.next_sibling;

            let bits = syntax_types::kind_bits(Kind::Node(rec.kind));
            let is_leaf = if rec.first_child == NodeLink::None {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            let interest = if structural_only_depth.0 > 0_usize {
                self.visitor.structural_interest(bits)
            } else {
                self.visitor.interest(bits)
            };
            if interest == NodeInterest::SkipSubtree
                || (is_leaf == Flag::Raised
                    && matches!(
                        interest,
                        NodeInterest::DescendOnly | NodeInterest::AncestorsOnly
                    ))
            {
                continue;
            }
            let next_leave = if interest == NodeInterest::DescendOnly {
                FrameLeave::None
            } else if interest == NodeInterest::AncestorsOnly {
                let decision = self.visitor.enter_ancestor(current, bits)?;
                let MdEnterStep::Descend { leave, depth } =
                    md_decision_step(decision, current, structural_only_depth)
                else {
                    continue;
                };
                structural_only_depth = depth;
                leave
            } else {
                let node_facts = record_facts(rec);
                if is_leaf == Flag::Raised {
                    self.visitor.visit_leaf(current, node_facts)?;
                    continue;
                }
                let decision = self.visitor.enter(current, node_facts)?;
                let MdEnterStep::Descend { leave, depth } =
                    md_decision_step(decision, current, structural_only_depth)
                else {
                    continue;
                };
                structural_only_depth = depth;
                leave
            };
            stack.push(WalkFrame {
                next: rec.first_child,
                leave: next_leave,
            });
        }
        Ok(())
    }
}

impl<I: Instruments> SyntaxTreeServicePort for MdTreeService<'_, I> {
    type Node = MdNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = MdPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        MdNode(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        match self.record(node) {
            ArenaSlot::Found(rec) => record_facts(rec),
            ArenaSlot::Missing => NodeFacts {
                kind: syntax_types::kind_bits(Kind::Token(Token::ErrorLex)),
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(0_u32),
                },
            },
        }
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        match self.record(node) {
            ArenaSlot::Found(rec) => syntax_types::kind_bits(Kind::Node(rec.kind)),
            ArenaSlot::Missing => syntax_types::kind_bits(Kind::Token(Token::ErrorLex)),
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        match self.record(node) {
            ArenaSlot::Found(rec) if rec.first_child == NodeLink::None => Flag::Raised,
            ArenaSlot::Found(_) | ArenaSlot::Missing => Flag::Lowered,
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        let ArenaSlot::Found(rec) = self.record(node) else {
            return SiblingEdges::Both;
        };
        match (rec.prev_sibling, rec.next_sibling) {
            (NodeLink::Node(_), NodeLink::Node(_)) => SiblingEdges::Both,
            (NodeLink::None, NodeLink::Node(_)) => SiblingEdges::NoPrev,
            (NodeLink::Node(_), NodeLink::None) => SiblingEdges::NoNext,
            (NodeLink::None, NodeLink::None) => SiblingEdges::Neither,
        }
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        match self.record(node) {
            ArenaSlot::Found(rec) => rec.operator,
            ArenaSlot::Missing => NodeOperator::Absent,
        }
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        let ArenaSlot::Found(rec) = self.record(node) else {
            return;
        };
        let mut cursor = rec.first_child;
        while let NodeLink::Node(child) = cursor {
            out.0.push(child);
            cursor = match self.record(child) {
                ArenaSlot::Found(child_rec) => child_rec.next_sibling,
                ArenaSlot::Missing => NodeLink::None,
            };
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        let ArenaSlot::Found(rec) = self.record(node) else {
            return;
        };
        let mut cursor = rec.first_child;
        while let NodeLink::Node(child) = cursor {
            if let ArenaSlot::Found(child_rec) = self.record(child) {
                if child_rec.field == field {
                    out.0.push(child);
                }
                cursor = child_rec.next_sibling;
            } else {
                break;
            }
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let ArenaSlot::Found(rec) = self.record(node) else {
            return FieldChild::Absent;
        };
        let mut matched = SingleFieldMatch::Absent;
        let mut cursor = rec.first_child;
        while let NodeLink::Node(child) = cursor {
            let ArenaSlot::Found(child_rec) = self.record(child) else {
                break;
            };
            if child_rec.field == field {
                match matched {
                    SingleFieldMatch::Absent => matched = SingleFieldMatch::Single(child),
                    SingleFieldMatch::Single(_) => return FieldChild::Multiple,
                }
            }
            cursor = child_rec.next_sibling;
        }
        match matched {
            SingleFieldMatch::Absent => FieldChild::Absent,
            SingleFieldMatch::Single(single) => FieldChild::Single(single),
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let lazy = self.lazy_tokens();
        let Some(range) = lazy.ranges.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let start = schemas::u32_to_usize(range.start.0);
        let end = schemas::u32_to_usize(range.end.0);
        let Some(slice) = lazy.tokens.get(start..end) else {
            return;
        };
        token_sink::push_selected_tokens(slice, selection, &mut out.0);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let lazy = self.lazy_tokens();
        token_sink::push_selected_tokens(&lazy.tokens, selection, &mut out.0);
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let ArenaSlot::Found(rec) = self.record(node) else {
            return Ok(SyntaxValue::Absent);
        };
        Ok(facts::node_fact(rec, self.text_buf, property).unwrap_or(SyntaxValue::Absent))
    }

    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let ArenaSlot::Found(rec) = self.record(node) else {
            return Ok(SyntaxFactBytes::Absent);
        };
        match facts::borrowed_node_fact(rec, self.text_buf, property) {
            BorrowedMdFact::Text(text) => Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                text.0.as_bytes(),
            ))),
            BorrowedMdFact::NonText | BorrowedMdFact::Absent => Ok(SyntaxFactBytes::Absent),
        }
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if property != SyntaxProperty::StaticName {
            return Err(WalkError::Unsupported);
        }
        let ArenaSlot::Found(rec) = self.record(owner) else {
            return Ok(SyntaxValue::Absent);
        };
        if token.span.start < rec.span.start || token.span.end > rec.span.end {
            return Ok(SyntaxValue::Absent);
        }
        Ok(
            facts::token_fact(token, self.source, self.bom, property)
                .unwrap_or(SyntaxValue::Absent),
        )
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        if span.start > span.end {
            out.0.clear();
            return;
        }
        let mut stack = vec![node];
        while let Some(cur) = stack.pop() {
            self.tokens(cur, selection, out);
            if let ArenaSlot::Found(rec) = self.record(cur) {
                if cur != node
                    && let NodeLink::Node(sibling) = rec.next_sibling
                {
                    stack.push(sibling);
                }
                if let NodeLink::Node(child) = rec.first_child {
                    stack.push(child);
                }
            }
        }
    }

    #[inline]
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Supported(self.absent_nodes)
    }

    #[inline]
    fn token_kind_masks(&self) -> TokenKindMasks {
        let present = self.lazy_tokens().token_kinds;
        TokenKindMasks { availability: MaskAvailability::Supported, present: present, adjacent: present }
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.lazy_tokens().token_kinds[kind]
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments
                .measure(MarkdownPoint::Comments.into(), || {
                    comments::collect_comments(self.nodes, self.source, self.bom)
                })
        })
    }

    #[inline]
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    #[inline]
    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }

    #[inline]
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    #[inline]
    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        match filter {
            BindingNodeFilter::ZeroRead
            | BindingNodeFilter::ZeroValueRead
            | BindingNodeFilter::SingleRead
            | BindingNodeFilter::Unbound
            | BindingNodeFilter::AlternativeDeclarations
            | BindingNodeFilter::Shadowed
            | BindingNodeFilter::WriteWithoutRead
            | BindingNodeFilter::AllBindings => out.0.clear(),
        }
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let MdNode(_) = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let MdNode(_) = node;
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => NodeLookup::Absent,
        }
    }

    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        ancestors.0.clear();
        self.semantic_edge(node, edge)
    }

    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        let MdNode(_) = node;
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => Flag::Lowered,
        }
    }
}
