//! Flat-arena `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `html5gum`.

use super::constants::{BOM, CHILD_VEC_INIT_CAP, PROVIDER_IDENTITY, WALK_STACK_INIT_CAP};
use super::passes::facts::{self, FastFactText, HtmlPropertyGroup};
use super::passes::parse_state::{self, ActiveTagKind, HtmlTreeBuilder};
use super::passes::parse_tree::NextLexerState;
use super::passes::tokens::DirectTokenContext;
use super::passes::{arena_ops, bindings, parse, tokens, tree};
use super::schemas;
use super::types::{
    ArenaNodeKind, DirectTokenScratch, FactMiss, HtmlArena, HtmlBytePos, HtmlByteSlice, HtmlNode,
    HtmlPoint, HtmlTextBuffer, HtmlTreeInput, HtmlTreeStorage, IdBindingTable, NodeIdx, SourceText,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, HtmlDialect, Kind};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use core::convert::Infallible;
use html5gum::{Emitter, Error as GumError, State, Tokenizer};
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, WalkDecision,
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

/// Thin `html5gum::Emitter` callback wrapper driving `HtmlTreeBuilder` during one parse pass.
pub(super) struct HtmlGumSink<'a>(HtmlTreeBuilder<'a>);

impl<'a> From<HtmlTreeBuilder<'a>> for HtmlGumSink<'a> {
    fn from(builder: HtmlTreeBuilder<'a>) -> Self {
        Self(builder)
    }
}

impl Emitter for HtmlGumSink<'_> {
    type Token = Infallible;

    #[inline]
    fn move_position(&mut self, offset: isize) {
        self.0.pos = HtmlBytePos(self.0.pos.0.saturating_add_signed(offset));
    }

    fn set_last_start_tag(&mut self, last_start_tag: Option<&[u8]>) {
        if let Some(bytes) = last_start_tag {
            self.0.set_last_start_tag_bytes(HtmlByteSlice(bytes));
        } else {
            self.0.clear_last_start_tag();
        }
    }

    fn emit_eof(&mut self) {
        self.0.finish_eof();
    }
    fn emit_error(&mut self, error: GumError) {
        self.0.record_parse_error(error);
    }
    #[inline]
    fn pop_token(&mut self) -> Option<Self::Token> {
        None
    }
    #[inline]
    fn init_string(&mut self) {
        self.0.begin_text_run();
    }
    #[inline]
    fn emit_string(&mut self, c: &[u8]) {
        self.0.push_text_bytes(HtmlByteSlice(c));
    }
    fn start_open_tag(&mut self) {
        self.0.begin_taglike();
    }
    fn init_start_tag(&mut self) {
        self.0.begin_tag(ActiveTagKind::Start);
    }
    fn init_end_tag(&mut self) {
        self.0.begin_tag(ActiveTagKind::End);
    }
    fn init_comment(&mut self) {
        self.0.begin_comment();
    }
    fn init_doctype(&mut self) {
        self.0.begin_doctype();
    }
    fn init_processing_instruction(&mut self) {
        self.0.begin_comment();
    }

    fn emit_current_tag(&mut self) -> Option<State> {
        match self.0.complete_current_tag() {
            NextLexerState::Switch(state) => Some(state),
            NextLexerState::Keep => None,
        }
    }

    fn emit_current_comment(&mut self) {
        self.0.complete_current_comment();
    }
    fn emit_current_doctype(&mut self) {
        self.0.complete_current_doctype();
    }
    fn emit_current_processing_instruction(&mut self) {
        self.0.complete_current_comment();
    }
    fn set_self_closing(&mut self) {
        self.0.mark_self_closing();
    }
    fn set_force_quirks(&mut self) {
        self.0.doctype_force_quirks = Flag::Raised;
    }
    fn push_tag_name(&mut self, s: &[u8]) {
        self.0.cur_tag_name.0.extend_from_slice(s);
    }
    fn push_comment(&mut self, s: &[u8]) {
        self.0.cur_comment.0.extend_from_slice(s);
    }
    fn push_doctype_name(&mut self, s: &[u8]) {
        self.0.doctype_name.0.extend_from_slice(s);
    }
    fn init_attribute(&mut self) {
        self.0.begin_attribute();
    }

    fn push_attribute_name(&mut self, s: &[u8]) {
        self.0.cur_attr_name.0.extend_from_slice(s);
        self.0.attr_name_end = self.0.pos;
    }
    fn init_attribute_value(&mut self) {
        self.0.attr_has_value = Flag::Raised;
        self.0.attr_val_end = self.0.pos;
    }
    fn push_attribute_value(&mut self, s: &[u8]) {
        self.0.cur_attr_val.0.extend_from_slice(s);
        self.0.attr_val_end = self.0.pos;
    }
    fn set_doctype_public_identifier(&mut self, value: &[u8]) {
        self.0.set_doctype_public(HtmlByteSlice(value));
    }
    fn set_doctype_system_identifier(&mut self, value: &[u8]) {
        self.0.set_doctype_system(HtmlByteSlice(value));
    }
    fn push_doctype_public_identifier(&mut self, s: &[u8]) {
        self.0.doctype_public.0.extend_from_slice(s);
    }
    fn push_doctype_system_identifier(&mut self, s: &[u8]) {
        self.0.doctype_system.0.extend_from_slice(s);
    }
    fn push_processing_instruction_target(&mut self, value: &[u8]) {
        self.0.cur_comment.0.extend_from_slice(value);
    }
    fn push_processing_instruction_data(&mut self, value: &[u8]) {
        self.0.cur_comment.0.extend_from_slice(value);
    }
    fn current_is_appropriate_end_tag_token(&mut self) -> bool {
        self.0.is_appropriate_end_tag() == Flag::Raised
    }
    fn adjusted_current_node_present_but_not_in_html_namespace(&mut self) -> bool {
        self.0.is_in_foreign_namespace() == Flag::Raised
    }
}

/// Local tree-reader selection wired by the adapter factory.
pub(super) trait HtmlTreeSession<I> {
    /// Borrowed read-only syntax tree implementation for one parsed HTML5 file.
    type Tree<'a>: SyntaxTreeServicePort + From<HtmlTreeInput<'a, I>>
    where
        Self: 'a,
        I: 'a;
}

/// Local single-pass `html5gum::Emitter` selection bound to one HTML5 session.
trait HtmlEmitterSessionServicePort {
    /// Concrete `html5gum::Emitter` constructed from `HtmlTreeBuilder` for one parse pass.
    type Emitter<'a>: Emitter<Token = Infallible>
    where
        Self: 'a;

    /// Prepare the document root and construct a scoped `html5gum::Emitter` for one parse pass.
    fn emitter<'a>(
        &'a mut self,
        source: SourceText<'a>,
        bom: Offset,
        source_len: Offset,
    ) -> Self::Emitter<'a>;
}

/// Flat-arena HTML5 syntax-tree outbound adapter backed by `html5gum`.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeHtml5gumTreeAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I: Instruments> SyntaxTreeHtml5gumTreeAdapter<I> {
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreeHtml5gumTreeAdapter<I> {
    type Storage = HtmlTreeStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(HtmlPoint::Storage.into(), || HtmlTreeStorage {
                arena: arena_ops::empty_arena(),
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(HtmlPoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments
            .measure(HtmlPoint::ProviderIdentity.into(), || {
                NameText::from(PROVIDER_IDENTITY)
            })
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = HtmlTreeSessionService<'a, I, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable storage.
pub(super) struct HtmlTreeSessionService<'a, I, C> {
    /// Owning adapter carrying instruments.
    adapter: &'a SyntaxTreeHtml5gumTreeAdapter<I>,
    /// Downstream engine consumer walking the borrowed flat arena.
    consumer: &'a mut C,
    /// Reusable worker-local flat-arena storage.
    storage: &'a mut HtmlTreeStorage,
}

impl<'a, I, C>
    From<(
        &'a SyntaxTreeHtml5gumTreeAdapter<I>,
        TreeSessionContext<'a, C, HtmlTreeStorage>,
    )> for HtmlTreeSessionService<'a, I, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeHtml5gumTreeAdapter<I>,
            TreeSessionContext<'a, C, HtmlTreeStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

impl<I, C> HtmlEmitterSessionServicePort for HtmlTreeSessionService<'_, I, C> {
    type Emitter<'a>
        = HtmlGumSink<'a>
    where
        Self: 'a;

    fn emitter<'a>(
        &'a mut self,
        source: SourceText<'a>,
        bom: Offset,
        source_len: Offset,
    ) -> Self::Emitter<'a> {
        parse::prepare_document_root(source_len, &mut self.storage.arena);
        Self::Emitter::from(parse_state::create_builder(
            source,
            bom,
            &mut self.storage.arena,
        ))
    }
}

impl<I, C> SyntaxTreeSessionServicePort for HtmlTreeSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
    Self: HtmlTreeSession<I>,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if HtmlDialect::from(file) == HtmlDialect::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let bytes = <&[u8]>::from(source);
        let source_len = schemas::validate_source_len(bytes.len())?;
        let Ok(full_text) = str::from_utf8(bytes) else {
            return Err(WalkError::Rejected);
        };
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let Ok(bom_len) = u32::try_from(full_text.len().saturating_sub(body_text.len())) else {
            return Err(WalkError::Library);
        };
        let bom = Offset::from(bom_len);

        let parse_start = self.adapter.instruments.enter(HtmlPoint::Parse.into());
        let sink = self.emitter(SourceText(body_text), bom, source_len);
        let finished = Tokenizer::new_with_emitter(body_text, sink).finish();
        debug_assert!(finished.is_ok(), "in-memory &str reader is infallible");
        self.adapter.instruments.leave(parse_start, &[]);

        let walk_result = {
            let view = <Self as HtmlTreeSession<I>>::Tree::from(HtmlTreeInput {
                arena: &self.storage.arena,
                source: SourceText(body_text),
                bom,
                source_len,
                instruments: &self.adapter.instruments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        arena_ops::clear_and_trim_arena(&mut self.storage.arena);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Preorder traversal frame for `HtmlPreorderWalkService`.
enum HtmlWalkFrame {
    /// Enter or visit `HtmlNode`.
    Enter(HtmlNode),
    /// Leave `HtmlNode` after all descendants finish.
    Leave(HtmlNode),
    /// Restore `DescendStructuralOnly` depth and leave `HtmlNode` after all descendants finish.
    LeaveStructural(HtmlNode),
}

/// Bound preorder traversal session pairing `HtmlTreeService` with one engine visitor.
pub(crate) struct HtmlPreorderWalkService<'a, T, V> {
    /// Borrowed HTML5 syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for HtmlPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, V> PreorderWalkServicePort for HtmlPreorderWalkService<'_, HtmlTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<HtmlNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        let mut kids = NodeList(Vec::with_capacity(CHILD_VEC_INIT_CAP));
        let mut structural_only_depth = 0_usize;
        stack.push(HtmlWalkFrame::Enter(self.tree.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                HtmlWalkFrame::Leave(node) => self.visitor.leave(node),
                HtmlWalkFrame::LeaveStructural(node) => {
                    structural_only_depth = structural_only_depth.saturating_sub(1_usize);
                    self.visitor.leave(node);
                }
                HtmlWalkFrame::Enter(node) => {
                    let Ok(entry) = facts::resolve_node(self.tree.arena, node) else {
                        continue;
                    };
                    let kind = syntax_types::kind_bits(Kind::Node(schemas::node_kind(entry.kind)));
                    let leaf = schemas::is_leaf(entry.kind);
                    let interest = if structural_only_depth > 0_usize {
                        self.visitor.structural_interest(kind)
                    } else {
                        self.visitor.interest(kind)
                    };
                    let descend = match interest {
                        NodeInterest::SkipSubtree => Flag::Lowered,
                        NodeInterest::DescendOnly => {
                            if leaf == Flag::Lowered {
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                        NodeInterest::AncestorsOnly if leaf == Flag::Raised => Flag::Lowered,
                        NodeInterest::Visit if leaf == Flag::Raised => {
                            self.visitor.visit_leaf(node, self.tree.node(node))?;
                            Flag::Lowered
                        }
                        NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                            let decision = if interest == NodeInterest::AncestorsOnly {
                                self.visitor.enter_ancestor(node, kind)?
                            } else {
                                let node_facts = self.tree.node(node);
                                self.visitor.enter(node, node_facts)?
                            };
                            match decision {
                                WalkDecision::Descend => {
                                    stack.push(HtmlWalkFrame::Leave(node));
                                    Flag::Raised
                                }
                                WalkDecision::DescendStructuralOnly => {
                                    structural_only_depth =
                                        structural_only_depth.saturating_add(1_usize);
                                    stack.push(HtmlWalkFrame::LeaveStructural(node));
                                    Flag::Raised
                                }
                                WalkDecision::SkipSubtree => Flag::Lowered,
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.0.clear();
                        self.tree.children(node, &mut kids);
                        stack.extend(kids.0.iter().rev().copied().map(HtmlWalkFrame::Enter));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Read-only flat-arena `SyntaxTreeServicePort` view over one parsed `HtmlArena`.
pub(super) struct HtmlTreeService<'ast, I> {
    /// Borrowed flat-arena HTML5 document for this file.
    arena: &'ast HtmlArena,
    /// Borrowed UTF-8 source text (after optional BOM).
    source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Full source length in bytes (including BOM).
    source_len: Offset,
    /// Worker instrumentation kit.
    instruments: &'ast I,
    /// Lazily materialized HTML comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily materialized document-scoped HTML5 `id` binding table.
    bindings: OnceCell<IdBindingTable>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<HtmlTextBuffer>,
    /// Reusable per-file scratch buffers for `direct_tokens`.
    direct_tok_scratch: RefCell<DirectTokenScratch>,
}

impl<'ast, I> From<HtmlTreeInput<'ast, I>> for HtmlTreeService<'ast, I> {
    fn from(input: HtmlTreeInput<'ast, I>) -> Self {
        Self {
            arena: input.arena,
            source: input.source,
            bom: input.bom,
            source_len: input.source_len,
            instruments: input.instruments,
            comments: OnceCell::new(),
            bindings: OnceCell::new(),
            expr_key_scratch: RefCell::new(HtmlTextBuffer(String::new())),
            direct_tok_scratch: RefCell::new(DirectTokenScratch {
                child_spans: Vec::new(),
                pending: Vec::new(),
            }),
        }
    }
}

/// Outcome of validating a declaration edge query on an HTML `Attribute` node.
enum AttrDeclLookup {
    /// Edge is not `SemanticEdge::Declaration` or node is not an `Attribute`.
    Absent,
    /// Valid `Attribute` node index for `id` binding resolution.
    Found(NodeIdx),
}

impl<I: Instruments> HtmlTreeService<'_, I> {
    /// Lazily initialize the HTML5 document-scoped `id` binding table on first demand.
    fn id_bindings(&self) -> &IdBindingTable {
        self.bindings.get_or_init(|| {
            self.instruments.measure(HtmlPoint::Bindings.into(), || {
                bindings::collect_id_bindings(self.arena, self.source)
            })
        })
    }

    /// Return the node index when `edge == SemanticEdge::Declaration` on an HTML `Attribute`.
    #[inline]
    fn attr_decl_idx(&self, node: HtmlNode, edge: SemanticEdge) -> AttrDeclLookup {
        let SemanticEdge::Declaration = edge else {
            return AttrDeclLookup::Absent;
        };
        let Ok(entry) = facts::resolve_node(self.arena, node) else {
            return AttrDeclLookup::Absent;
        };
        if entry.kind == ArenaNodeKind::Attribute {
            AttrDeclLookup::Found(node.idx)
        } else {
            AttrDeclLookup::Absent
        }
    }

    /// Take the reusable expression-key scratch buffer without holding a `RefCell` borrow.
    fn take_expr_key_scratch(&self) -> HtmlTextBuffer {
        HtmlTextBuffer(core::mem::take(&mut self.expr_key_scratch.borrow_mut().0))
    }
}

impl<I: Instruments> SyntaxTreeServicePort for HtmlTreeService<'_, I> {
    type Node = HtmlNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = HtmlPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        HtmlNode {
            idx: NodeIdx(0_u32),
            field: FieldCode::NO_FIELD,
            edges: SiblingEdges::Neither,
        }
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        let Ok(entry) = facts::resolve_node(self.arena, node) else {
            return NodeFacts {
                kind: syntax_types::kind_bits(Kind::Node(Node::Document)),
                field: node.field,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(0_u32),
                },
            };
        };
        NodeFacts {
            kind: syntax_types::kind_bits(Kind::Node(schemas::node_kind(entry.kind))),
            field: node.field,
            tag: OperatorTag::Absent,
            span: schemas::node_span(entry, self.source_len),
        }
    }
    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        facts::resolve_node(self.arena, node).map_or(Flag::Raised, |e| schemas::is_leaf(e.kind))
    }
    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        node.edges
    }
    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let HtmlNode { .. } = node;
        NodeOperator::Absent
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        tree::push_children(self.arena, node, &mut out.0);
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        tree::push_field_children(self.arena, node, field, &mut out.0);
    }
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        tree::find_field_child(self.arena, node, field)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let mut scratch = self.direct_tok_scratch.borrow_mut();
        let mut ctx = DirectTokenContext {
            out: &mut out.0,
            scratch: &mut scratch,
        };
        ctx.emit_direct_tokens(self.arena, node, self.source_len, selection);
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        match facts::classify_property(property) {
            HtmlPropertyGroup::Local => {
                Ok(
                    facts::node_local_fact(self.arena, node, self.source, self.bom, property)
                        .unwrap_or(SyntaxValue::Absent),
                )
            }
            HtmlPropertyGroup::Binding => {
                let Ok(entry) = facts::resolve_node(self.arena, node) else {
                    return Ok(SyntaxValue::Absent);
                };
                if entry.kind != ArenaNodeKind::Attribute {
                    return Ok(SyntaxValue::Absent);
                }
                Ok(bindings::resolve_binding_fact(
                    self.id_bindings(),
                    node.idx,
                    property,
                ))
            }
            HtmlPropertyGroup::Unsupported => Err(WalkError::Unsupported),
        }
    }

    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        match facts::fast_fact_text(self.arena, node, self.source, self.bom, property) {
            FastFactText::Found(text) => {
                return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                    text.0.as_bytes(),
                )));
            }
            FastFactText::Absent => return Ok(SyntaxFactBytes::Absent),
            FastFactText::Delegate => {}
        }
        if property == SyntaxProperty::ExpressionKey {
            let mut scratch = self.take_expr_key_scratch();
            scratch.0.clear();
            let outcome =
                match facts::write_expression_key(self.arena, node, self.source, &mut scratch) {
                    Ok(()) => SyntaxFactBytes::from(scratch.0.as_str()),
                    Err(FactMiss::Inapplicable | FactMiss::Overflow) => SyntaxFactBytes::Absent,
                };
            facts::restore_expr_key_scratch(scratch, &mut self.expr_key_scratch.borrow_mut());
            return Ok(outcome);
        }
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            Ok(SyntaxFactBytes::Text(text))
        } else {
            Ok(SyntaxFactBytes::Absent)
        }
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        let Ok(entry) = facts::resolve_node(self.arena, owner) else {
            return Ok(SyntaxValue::Absent);
        };
        let owner_span = schemas::node_span(entry, self.source_len);
        if token.span.start < owner_span.start || token.span.end > owner_span.end {
            return Ok(SyntaxValue::Absent);
        }
        if property == SyntaxProperty::StaticName {
            let text = facts::slice_source(self.source, self.bom, token.span);
            if text.0.is_empty() && token.span.start < token.span.end {
                Ok(SyntaxValue::Absent)
            } else {
                Ok(SyntaxValue::Text(text.0.into()))
            }
        } else {
            Err(WalkError::Unsupported)
        }
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
        out.0.extend_from_slice(&self.arena.diagnostics);
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.arena.token_masks.present[kind]
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        let target = if span.start < span.end {
            span
        } else if let Ok(entry) = facts::resolve_node(self.arena, node) {
            schemas::node_span(entry, self.source_len)
        } else {
            return;
        };
        tokens::span_tokens(&self.arena.tokens, target, selection, &mut out.0);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        tokens::file_tokens(&self.arena.tokens, selection, &mut out.0);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        self.arena.token_masks
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(HtmlPoint::Comments.into(), || {
                tokens::collect_comments(self.arena, self.source, self.bom)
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
        let HtmlNode { .. } = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        match self.attr_decl_idx(node, edge) {
            AttrDeclLookup::Found(idx) => bindings::resolve_decl_edge(self.id_bindings(), idx),
            AttrDeclLookup::Absent => NodeLookup::Absent,
        }
    }

    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        match self.attr_decl_idx(node, edge) {
            AttrDeclLookup::Found(idx) => bindings::resolve_decl_edge_with_ancestors(
                self.id_bindings(),
                idx,
                &mut ancestors.0,
            ),
            AttrDeclLookup::Absent => NodeLookup::Absent,
        }
    }

    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
}
