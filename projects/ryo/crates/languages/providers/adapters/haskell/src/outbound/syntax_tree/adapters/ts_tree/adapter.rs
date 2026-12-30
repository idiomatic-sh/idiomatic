//! Pure-Rust flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for Haskell.

use super::passes::facts::{self, FastFactText, ParseFailure};
use super::passes::{bindings, expr_key, qualified, tokens};
use super::schemas;
use super::types::{
    CommentScratch, HsBindings, HsNode, KeyBuffer, QualifiedText, ScopeAction, SourceText, SpanKey,
    TreePoint, TsTreeInput, TsTreeStorage, TsTreeViewSpec,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::HsSessionState;
use crate::settings::Settings;
use core::cell::{OnceCell, RefCell};
use core::marker::PhantomData;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, DeclOutcome, LexicalScopeId, SemanticAnchorQuery, SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    KindMask, NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use ryo_parser::{FlatNode, ParserSource};
use ryo_parser_haskell::{HaskellCommentSpan, HaskellField, HaskellLexToken, HaskellNodeKind};

/// Internal view-binding contract mapping `TsTreeSessionService` to its borrowed `SyntaxTreeServicePort`.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed Haskell file.
    type View<'v>: SyntaxTreeServicePort
    where
        'a: 'v;

    /// Build a borrowed read-only syntax tree over `spec`.
    fn view<'v>(&self, spec: TsTreeViewSpec<'v>) -> Self::View<'v>
    where
        'a: 'v;
}

/// Pure-Rust flat-preorder Haskell syntax-tree adapter (zero C FFI).
pub(super) struct SyntaxTreeTsTreeAdapter<I, G, F, S> {
    /// Configured Haskell language settings.
    settings: Settings,
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// Field-code encoder injected by the provider.
    nodes: G,
    /// Shared zero-sized factory producing per-file `LexicalScopeServicePort` instances.
    scope_factory: F,
    /// Marker tying the concrete `LexicalScopeServicePort` type.
    scope_marker: PhantomData<fn() -> S>,
}

impl<I: Clone, G: Clone, F: Clone, S> Clone for SyntaxTreeTsTreeAdapter<I, G, F, S> {
    fn clone(&self) -> Self {
        Self {
            settings: self.settings,
            instruments: self.instruments.clone(),
            nodes: self.nodes.clone(),
            scope_factory: self.scope_factory.clone(),
            scope_marker: PhantomData,
        }
    }
}

impl<I, G, F, S> SyntaxTreeTsTreeAdapter<I, G, F, S>
where
    I: Instruments,
{
    /// Bind the adapter to Haskell settings, instruments, field-code service, and scope factory.
    pub(super) const fn new(
        settings: Settings,
        instruments: I,
        nodes: G,
        scope_factory: F,
    ) -> Self {
        Self {
            settings,
            instruments,
            nodes,
            scope_factory,
            scope_marker: PhantomData,
        }
    }
}

impl<I, G, F, S> SyntaxTreeOutboundPort for SyntaxTreeTsTreeAdapter<I, G, F, S>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Storage = TsTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TsTreeSessionService<'a, I, G, F, S, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TreePoint::Storage.into(), schemas::new_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(TreePoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments
            .measure(TreePoint::ProviderIdentity.into(), || {
                facts::edition_identity(self.settings.edition())
            })
    }
}

/// Bound per-worker session lending one borrowed `SyntaxTreeServicePort` per Haskell file.
pub(super) struct TsTreeSessionService<'a, I, G, F, S, C> {
    /// Owning adapter with settings and instruments.
    adapter: &'a SyntaxTreeTsTreeAdapter<I, G, F, S>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable flat parser storage.
    storage: &'a mut TsTreeStorage,
}

impl<'a, I, G, F, S, C>
    From<(
        &'a SyntaxTreeTsTreeAdapter<I, G, F, S>,
        HsSessionState<'a, C, TsTreeStorage>,
    )> for TsTreeSessionService<'a, I, G, F, S, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeTsTreeAdapter<I, G, F, S>,
            HsSessionState<'a, C, TsTreeStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

impl<'a, I, G, F, S, C> SyntaxTreeViewServicePort<'a> for TsTreeSessionService<'a, I, G, F, S, C>
where
    I: Instruments,
    G: NodeServicePort,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    type View<'v>
        = TsTreeService<'v, I, G, F, S>
    where
        'a: 'v;

    fn view<'v>(&self, spec: TsTreeViewSpec<'v>) -> Self::View<'v>
    where
        'a: 'v,
    {
        Self::View::from(TsTreeInput {
            nodes: spec.nodes,
            tokens: spec.tokens,
            comment_spans: spec.comment_spans,
            token_kinds: spec.token_kinds,
            source: spec.source,
            source_len: spec.source_len,
            nodes_port: &self.adapter.nodes,
            instruments: &self.adapter.instruments,
            scope_factory: &self.adapter.scope_factory,
            comments: spec.comments,
            scope_marker: PhantomData,
        })
    }
}

impl<I, G, F, S, C> SyntaxTreeSessionServicePort for TsTreeSessionService<'_, I, G, F, S, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0_u8) {
            return Err(WalkError::Library);
        }
        let bytes = <&[u8]>::from(source);
        let source_len = Offset::from(schemas::try_usize_to_u32(bytes.len())?);
        let Ok(text) = core::str::from_utf8(bytes) else {
            facts::reset_storage(self.storage);
            return Err(WalkError::Rejected);
        };

        facts::reset_storage(self.storage);
        let parse_res = self
            .adapter
            .instruments
            .measure(TreePoint::Parse.into(), || {
                self.storage
                    .parser
                    .parse(ParserSource::from(text))
                    .map(|parsed| parsed.extra)
            });

        let summary = match parse_res {
            Ok(summary) => summary,
            Err(err) => {
                if let ParseFailure::Syntax(span) = facts::classify_parse_error(err) {
                    self.storage.diagnostics.push(span);
                    for diag in &self.storage.diagnostics {
                        self.consumer.syntax_diagnostic(*diag);
                    }
                    facts::reset_storage(self.storage);
                    return Err(WalkError::Rejected);
                }
                facts::reset_storage(self.storage);
                return Err(WalkError::Library);
            }
        };

        let token_kinds = schemas::build_token_mask(summary);
        let mut local_storage = core::mem::replace(&mut *self.storage, schemas::new_storage());
        let walk_result = {
            let Ok(tree) = local_storage.parser.tree() else {
                *self.storage = local_storage;
                facts::reset_storage(self.storage);
                return Err(WalkError::Library);
            };
            let view = self.view(TsTreeViewSpec {
                nodes: tree.as_slice(),
                tokens: local_storage.parser.tokens(),
                comment_spans: local_storage.parser.comment_spans(),
                token_kinds,
                source: SourceText(text),
                source_len,
                comments: &mut local_storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        *self.storage = local_storage;
        facts::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only pure language-fact view over one validated flat preorder Haskell node slice.
pub(super) struct TsTreeService<'ast, I, G, F, S>
where
    S: LexicalScopeServicePort,
{
    /// Validated contiguous 16-byte flat preorder Haskell AST nodes.
    nodes: &'ast [FlatNode<HaskellNodeKind, HaskellField>],
    /// Pre-lexed Haskell tokens in source byte order.
    tokens: &'ast [HaskellLexToken],
    /// Captured comments, haddock comments, pragmas, and CPP directives in byte order.
    comment_spans: &'ast [HaskellCommentSpan],
    /// Exact bitset of lexical token kinds (including whitespace and trivia) present in the file.
    token_kinds: KindMask,
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length for root span.
    source_len: Offset,
    /// Field-code encoder.
    nodes_port: &'ast G,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Shared lexical scope service factory closure.
    scope_factory: &'ast F,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized comments, haddock, and pragmas frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily resolved import-aware qualified names keyed by `SpanKey`.
    qualified: OnceCell<FxHashMap<SpanKey, QualifiedText>>,
    /// Lazily built Haskell lexical scope and binding table with O(1) anchors.
    bindings: OnceCell<HsBindings<S>>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<KeyBuffer>,
}

impl<'ast, I, G, F, S> From<TsTreeInput<'ast, I, G, F, S>> for TsTreeService<'ast, I, G, F, S>
where
    S: LexicalScopeServicePort,
{
    fn from(input: TsTreeInput<'ast, I, G, F, S>) -> Self {
        Self {
            nodes: input.nodes,
            tokens: input.tokens,
            comment_spans: input.comment_spans,
            token_kinds: input.token_kinds,
            source: input.source,
            source_len: input.source_len,
            nodes_port: input.nodes_port,
            instruments: input.instruments,
            scope_factory: input.scope_factory,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings: OnceCell::new(),
            expr_key_scratch: RefCell::new(KeyBuffer(String::new())),
        }
    }
}

impl<I, G, F, S> TsTreeService<'_, I, G, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    /// Lazily build or borrow the import-aware qualified name lookup table.
    fn ensure_qualified(&self) -> &FxHashMap<SpanKey, QualifiedText> {
        self.qualified.get_or_init(|| {
            self.instruments.measure(TreePoint::Qualified.into(), || {
                qualified::collect_qualified_names(self.nodes, self.tokens, self.source)
            })
        })
    }

    /// Lazily build or borrow the shared lexical scope service and O(1) declaration anchors.
    fn ensure_bindings(&self) -> &HsBindings<S> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(TreePoint::Bindings.into(), || {
                let root_span = ByteSpan {
                    start: Offset::from(0_u32),
                    end: self.source_len,
                };
                let mut scope = (self.scope_factory)(self.instruments.clone(), root_span);
                let actions = bindings::collect_binding_actions(self.nodes, self.source);
                let mut anchors = FxHashMap::with_hasher(FxBuildHasher);
                for action in actions {
                    match action {
                        ScopeAction::PushScope(span) => {
                            let prev = scope.current_scope();
                            let pushed = scope.push_scope(span);
                            debug_assert!(pushed != prev, "pushed scope must differ from parent");
                        }
                        ScopeAction::PopScope => {
                            let prev = scope.current_scope();
                            let restored = scope.pop_scope();
                            debug_assert!(
                                restored != prev || prev == LexicalScopeId(0_usize),
                                "popped scope must restore parent",
                            );
                        }
                        ScopeAction::RecordNodeScope(span) => scope.record_node_scope(span),
                        ScopeAction::Declare {
                            name,
                            category,
                            decl_span,
                            node_span,
                            anchor,
                        } => {
                            scope.record_node_scope(decl_span);
                            if let DeclOutcome::Primary(_) = scope
                                .declare(bindings::decl_spec(name, category, decl_span, node_span))
                            {
                                anchors.extend([(node_span, anchor)]);
                            }
                        }
                        ScopeAction::ReadIfUndeclared {
                            name,
                            span,
                            builtin,
                        } => {
                            if scope.semantic_anchor(SemanticAnchorQuery {
                                span,
                                edge: SemanticEdge::Declaration,
                            }) == AnchorSpan::Absent
                            {
                                scope.record_node_scope(span);
                                match scope.record_ref(bindings::ref_spec(name, span, builtin)) {
                                    SymbolResolution::Symbol(_)
                                    | SymbolResolution::Builtin
                                    | SymbolResolution::Unbound => {}
                                }
                            }
                        }
                    }
                }
                HsBindings { scope, anchors }
            })
        })
    }
}

/// Bound linear-array preorder traversal session pairing a `TsTreeService` with one engine visitor.
pub(super) struct TsPreorderWalkService<'a, T, V> {
    /// Borrowed flat Haskell syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, G, F, S, V> PreorderWalkServicePort
    for TsPreorderWalkService<'_, TsTreeService<'_, I, G, F, S>, V>
where
    I: Instruments,
    G: NodeServicePort,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
    V: PreorderVisitorServicePort<HsNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let (nodes, source) = (self.tree.nodes, self.tree.source);
        let mut leaves = Vec::with_capacity(64_usize);
        let mut struct_depth = 0_usize;
        let mut idx = 0_usize;
        while idx < nodes.len() || !leaves.is_empty() {
            if let Some(&(end, _, _)) = leaves.last()
                && end <= idx
            {
                if let Some((_, node, structural)) = leaves.pop() {
                    if structural == Flag::Raised {
                        struct_depth = struct_depth.saturating_sub(1_usize);
                    }
                    self.visitor.leave(node);
                }
                continue;
            }
            let Some(&flat) = nodes.get(idx) else { break };
            let kind = schemas::flat_kind_bits(flat.kind());
            let leaf = schemas::flat_is_leaf(flat.kind());
            let end = schemas::u32_to_usize(u32::from(flat.subtree_end()))
                .clamp(idx.saturating_add(1_usize), nodes.len());
            let interest = if struct_depth > 0_usize {
                self.visitor.structural_interest(kind)
            } else {
                self.visitor.interest(kind)
            };
            idx = match interest {
                NodeInterest::SkipSubtree => end,
                NodeInterest::DescendOnly => {
                    if leaf == Flag::Lowered {
                        idx.saturating_add(1_usize)
                    } else {
                        end
                    }
                }
                NodeInterest::AncestorsOnly if leaf == Flag::Raised => end,
                NodeInterest::Visit if leaf == Flag::Raised => {
                    let node = HsNode(schemas::try_usize_to_u32(idx)?);
                    self.visitor
                        .visit_leaf(node, tokens::flat_node_facts(nodes, source, node, flat))?;
                    end
                }
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let node = HsNode(schemas::try_usize_to_u32(idx)?);
                    let dec = if interest == NodeInterest::AncestorsOnly {
                        self.visitor.enter_ancestor(node, kind)?
                    } else {
                        self.visitor
                            .enter(node, tokens::flat_node_facts(nodes, source, node, flat))?
                    };
                    match dec {
                        WalkDecision::Descend => {
                            leaves.push((end, node, Flag::Lowered));
                            idx.saturating_add(1_usize)
                        }
                        WalkDecision::DescendStructuralOnly => {
                            struct_depth = struct_depth.saturating_add(1_usize);
                            leaves.push((end, node, Flag::Raised));
                            idx.saturating_add(1_usize)
                        }
                        WalkDecision::SkipSubtree => end,
                    }
                }
            };
        }
        Ok(())
    }
}

impl<I, G, F, S> SyntaxTreeServicePort for TsTreeService<'_, I, G, F, S>
where
    I: Instruments,
    G: NodeServicePort,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    type Node = HsNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TsPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        let root_field = self.nodes_port.field_code(Field::None);
        debug_assert_eq!(
            root_field,
            FieldCode::NO_FIELD,
            "root field must encode to FieldCode::NO_FIELD"
        );
        HsNode(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        let flat = schemas::require_node(self.nodes, node);
        tokens::flat_node_facts(self.nodes, self.source, node, flat)
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::flat_is_leaf(schemas::require_node(self.nodes, node).kind())
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        schemas::sibling_edges_of(schemas::require_node(self.nodes, node).sibling_position())
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        tokens::node_operator(self.nodes, node, self.source)
    }

    #[inline]
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        schemas::push_children(self.nodes, node, &mut out.0);
    }

    #[inline]
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        schemas::push_field_children(self.nodes, node, field, &mut out.0);
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        schemas::find_field_child(self.nodes, node, field)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        tokens::push_node_tokens(
            self.nodes,
            self.tokens,
            self.comment_spans,
            node,
            selection,
            &mut out.0,
        );
    }

    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        match facts::fast_fact_text(self.nodes, node, self.source, property) {
            FastFactText::Found(text) => {
                return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                    text.0.as_bytes(),
                )));
            }
            FastFactText::Absent => return Ok(SyntaxFactBytes::Absent),
            FastFactText::Delegate => {}
        }
        if property == SyntaxProperty::ExpressionKey {
            let mut buf = KeyBuffer(core::mem::take(&mut self.expr_key_scratch.borrow_mut().0));
            expr_key::write_expression_key(self.nodes, node, self.source, &mut buf);
            let outcome = SyntaxFactBytes::from(buf.0.as_str());
            expr_key::restore_key_buffer(buf, &mut self.expr_key_scratch.borrow_mut());
            return Ok(outcome);
        }
        if property == SyntaxProperty::QualifiedName {
            let flat = schemas::require_node(self.nodes, node);
            if tokens::is_qualified_kind(flat.kind()) == Flag::Lowered {
                return Ok(SyntaxFactBytes::Absent);
            }
            let span = schemas::flat_span(flat);
            return if let Some(name) = self.ensure_qualified().get(&SpanKey::from(span)) {
                Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                    name.0.as_bytes(),
                )))
            } else {
                Ok(SyntaxFactBytes::Absent)
            };
        }
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            return Ok(SyntaxFactBytes::Text(text));
        }
        Ok(SyntaxFactBytes::Absent)
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        let flat = schemas::require_node(self.nodes, node);
        let span = schemas::flat_span(flat);
        if property == SyntaxProperty::QualifiedName {
            if tokens::is_qualified_kind(flat.kind()) == Flag::Lowered {
                return Ok(SyntaxValue::Absent);
            }
            return if let Some(name) = self.ensure_qualified().get(&SpanKey::from(span)) {
                Ok(SyntaxValue::Text(name.0.as_ref().into()))
            } else {
                Ok(SyntaxValue::Absent)
            };
        }
        if facts::is_binding_property(property) == Flag::Raised {
            return Ok(self.ensure_bindings().scope.query(span, property));
        }
        facts::node_fact(self.nodes, node, self.source, property)
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        if schemas::node_span(self.nodes, owner) == token.span {
            return self.fact(owner, property);
        }
        Ok(SyntaxValue::Absent)
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.reserve(0_usize);
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        schemas::flat_kind_bits(schemas::require_node(self.nodes, node).kind())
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
        let mut children = NodeList(Vec::new());
        while let Some(cur) = stack.pop() {
            self.tokens(cur, selection, out);
            if self.is_leaf(cur) == Flag::Lowered {
                children.0.clear();
                self.children(cur, &mut children);
                stack.extend(children.0.iter().rev().copied());
            }
        }
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let z = Offset::from(0_u32);
        self.span_tokens(self.root(), ByteSpan { start: z, end: z }, selection, out);
    }
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.token_kinds[kind]
    }
    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            let mut slot = self.comments_scratch.borrow_mut();
            match core::mem::replace(&mut *slot, CommentScratch::Taken) {
                CommentScratch::Available(buf) => {
                    self.instruments.measure(TreePoint::Comments.into(), || {
                        tokens::collect_comments_into(self.comment_spans, self.source, buf);
                    });
                    schemas::freeze_comments(buf)
                }
                CommentScratch::Taken => &[],
            }
        })
    }
    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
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
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let table = self.ensure_bindings();
        let AnchorSpan::Found(target_span) = table.scope.semantic_anchor(SemanticAnchorQuery {
            span: schemas::node_span(self.nodes, node),
            edge,
        }) else {
            return NodeLookup::Absent;
        };
        if let Some(&target) = table.anchors.get(&target_span) {
            NodeLookup::Found(target)
        } else {
            NodeLookup::Absent
        }
    }
    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let NodeLookup::Found(target) = self.semantic_edge(node, edge) else {
            return NodeLookup::Absent;
        };
        bindings::push_ancestors(self.nodes, target, &mut ancestors.0);
        NodeLookup::Found(target)
    }
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let HsNode(_) = entry;
        Err(WalkError::Unsupported)
    }
}
