//! Pure-Rust zero-copy flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for Elixir.

use super::constants::{EXPR_KEY_SCRATCH_CAP, PROVIDER_IDENTITY};
use super::passes::fast_facts::{self, FastFactText};
use super::passes::tokens::DirectTokensQuery;
use super::passes::{bindings, expr_key, facts, qualified, tokens};
use super::schemas;
use super::types::{
    BomWidth, CommentScratch, ExBindings, ExKeyBuffer, ExNameText, ExNode, ExQualifiedText,
    ExScopeAction, ExSourceText, ExSpanKey, ExTreeInput, ExTreePoint, ExTreeStorage, ScratchCap,
};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::ElixirSessionState;
use core::cell::{OnceCell, RefCell};
use core::marker::PhantomData;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, DeclOutcome, DeclPlacement, DeclSpec, RefSpec, ScopeId, SemanticAnchorQuery,
    SymbolResolution,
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
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::types::{FlatNode, ParserSource};
use ryo_parser_elixir::{CommentSpan, Field, LexToken, NodeKind, Operator};

/// Local tree-reader selection wired by the adapter factory.
pub(super) trait ExTreeSession<I, F, S> {
    /// Borrowed read-only syntax-tree view for one parsed Elixir file.
    type Tree<'ast, 'a>: SyntaxTreeServicePort + From<ExTreeInput<'ast, 'a, I, F>>
    where
        'ast: 'a,
        I: 'a,
        F: 'a,
        S: 'a;
}

/// Pure-Rust zero-copy flat-preorder Elixir syntax-tree outbound adapter.
#[derive(Debug)]
pub(super) struct SyntaxTreeTsTreeAdapter<I, F, S> {
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// Shared zero-sized factory closure producing per-file `LexicalScopeServicePort` instances.
    make_scope: F,
    /// Marker tying the concrete `LexicalScopeServicePort` output type to this adapter.
    scope_marker: PhantomData<fn() -> S>,
}

impl<I: Clone, F: Clone, S> Clone for SyntaxTreeTsTreeAdapter<I, F, S> {
    fn clone(&self) -> Self {
        Self {
            instruments: self.instruments.clone(),
            make_scope: self.make_scope.clone(),
            scope_marker: PhantomData,
        }
    }
}

impl<I: Instruments, F, S> SyntaxTreeTsTreeAdapter<I, F, S> {
    /// Bind the adapter to instruments and lexical scope constructor closure.
    pub(super) const fn new(instruments: I, make_scope: F) -> Self {
        Self {
            instruments,
            make_scope,
            scope_marker: PhantomData,
        }
    }
}

impl<I, F, S> SyntaxTreeOutboundPort for SyntaxTreeTsTreeAdapter<I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Storage = ExTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ExTreeSessionService<'a, I, F, S, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(ExTreePoint::Storage.into(), schemas::new_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(ExTreePoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments
            .measure(ExTreePoint::ProviderIdentity.into(), || {
                NameText::from(PROVIDER_IDENTITY)
            })
    }
}

/// Bound per-worker session lending one borrowed `ExTreeReader` per Elixir file.
pub(super) struct ExTreeSessionService<'a, I, F, S, C> {
    /// Owning adapter carrying instruments and scope constructor closure.
    adapter: &'a SyntaxTreeTsTreeAdapter<I, F, S>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable flat AST, token, draft, and bounded analysis scratch.
    storage: &'a mut ExTreeStorage,
}

impl<'a, I, F, S, C>
    From<(
        &'a SyntaxTreeTsTreeAdapter<I, F, S>,
        ElixirSessionState<'a, C, ExTreeStorage>,
    )> for ExTreeSessionService<'a, I, F, S, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeTsTreeAdapter<I, F, S>,
            ElixirSessionState<'a, C, ExTreeStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

/// Bound linear-array preorder traversal session over `ExTreeReader`.
pub(super) struct ExPreorderWalkService<'a, T, V> {
    /// Borrowed flat Elixir syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for ExPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, F, S, V> PreorderWalkServicePort
    for ExPreorderWalkService<'_, ExTreeReader<'_, '_, I, F, S>, V>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    V: PreorderVisitorServicePort<ExNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let (nodes, operators) = (self.tree.nodes, self.tree.operators);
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
                    let node = ExNode(schemas::try_node_index(idx)?);
                    self.visitor
                        .visit_leaf(node, schemas::flat_facts(operators, node, flat))?;
                    end
                }
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let node = ExNode(schemas::try_node_index(idx)?);
                    let dec = if interest == NodeInterest::AncestorsOnly {
                        self.visitor.enter_ancestor(node, kind)?
                    } else {
                        self.visitor
                            .enter(node, schemas::flat_facts(operators, node, flat))?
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

/// Read-only pure language-fact view over one validated flat preorder `&[FlatNode<NodeKind, Field>]`.
pub(super) struct ExTreeReader<'ast, 'a, I, F, S> {
    /// Borrowed flat preorder Elixir AST nodes (guaranteed non-empty and structurally validated).
    nodes: &'ast [FlatNode<NodeKind, Field>],
    /// Borrowed 1-to-1 operator tags aligned with `nodes`.
    operators: &'ast [Operator],
    /// Validated root `NodeKind::Source` at index `0`.
    root_node: FlatNode<NodeKind, Field>,
    /// Borrowed pre-lexed Elixir tokens in byte order.
    tokens: &'ast [LexToken],
    /// Borrowed full-source `#` comment spans in byte order.
    comment_spans: &'ast [CommentSpan],
    /// Exact lexical token-kind bitset accumulated during lexing.
    token_kinds: KindMask,
    /// Validated full UTF-8 source text.
    source: ExSourceText<'ast>,
    /// Leading UTF-8 BOM byte width (`0` or `3`).
    bom_len: BomWidth,
    /// Exclusive measurement kit.
    instruments: &'a I,
    /// Shared lexical scope service constructor closure.
    make_scope: &'a F,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized `#` comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily resolved alias-aware qualified names keyed by `ExSpanKey`.
    qualified: OnceCell<FxHashMap<ExSpanKey, ExQualifiedText>>,
    /// Lazily built Elixir lexical scope and binding table with O(1) anchors.
    bindings: OnceCell<ExBindings<S>>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<ExKeyBuffer>,
}

impl<'ast, 'a, I, F, S> From<ExTreeInput<'ast, 'a, I, F>> for ExTreeReader<'ast, 'a, I, F, S> {
    fn from(input: ExTreeInput<'ast, 'a, I, F>) -> Self {
        Self {
            nodes: input.nodes,
            operators: input.operators,
            root_node: input.root_node,
            tokens: input.tokens,
            comment_spans: input.comment_spans,
            token_kinds: input.token_kinds,
            source: input.source,
            bom_len: input.bom_len,
            instruments: input.instruments,
            make_scope: input.make_scope,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings: OnceCell::new(),
            expr_key_scratch: RefCell::new(ExKeyBuffer(String::new())),
        }
    }
}

impl<S: LexicalScopeServicePort> ExBindings<S> {
    /// Replay collected pure Elixir scope actions into `self.scope` and `self.anchors`.
    fn apply_actions(&mut self, actions: &[ExScopeAction<'_>]) {
        let mut saved_scopes: Vec<ScopeId> = Vec::with_capacity(16_usize);
        for action in actions {
            match *action {
                ExScopeAction::PushScope(span) => {
                    let saved = self.scope.current_scope();
                    let pushed = self.scope.push_scope(span);
                    debug_assert!(pushed != saved, "pushed scope must differ from parent");
                    saved_scopes.push(saved);
                }
                ExScopeAction::PopScope => {
                    let restored = self.scope.pop_scope();
                    if let Some(saved) = saved_scopes.pop() {
                        debug_assert!(restored == saved, "popped scope must restore parent");
                    }
                }
                ExScopeAction::Declare {
                    namespace,
                    name,
                    decl_span,
                    node_span,
                    anchor,
                    category,
                } => {
                    if let DeclOutcome::Primary(_) = self.scope.declare(DeclSpec {
                        namespace,
                        name: NameText::from(name.0),
                        kind: NameText::from(category),
                        decl_span,
                        node_span,
                        placement: DeclPlacement::CurrentScope,
                    }) {
                        self.anchors.extend([(node_span, anchor)]);
                    }
                }
                ExScopeAction::RecordRef {
                    namespace,
                    name,
                    span,
                    access,
                    builtin,
                } => match self.scope.record_ref(RefSpec {
                    namespace,
                    name: NameText::from(name.0),
                    span,
                    access,
                    builtin,
                }) {
                    SymbolResolution::Symbol(_)
                    | SymbolResolution::Builtin
                    | SymbolResolution::Unbound => {}
                },
            }
        }
    }
}

impl<I, F, S> ExTreeReader<'_, '_, I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    /// Resolve an `ExNode` handle to its validated [`FlatNode`], failing loudly if invalid.
    #[inline]
    fn flat_node(&self, node: ExNode) -> FlatNode<NodeKind, Field> {
        let idx = schemas::u32_to_usize(node.0);
        assert!(
            idx < self.nodes.len(),
            "invalid ExNode index {idx} out of {} flat nodes",
            self.nodes.len()
        );
        match self.nodes.get(idx) {
            Some(&flat) => flat,
            None => self.root_node,
        }
    }

    /// Lazily build or borrow the shared lexical scope service and O(1) declaration anchors.
    fn ensure_bindings(&self) -> &ExBindings<S> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(ExTreePoint::Bindings.into(), || {
                let root_span = schemas::flat_span(self.root_node);
                let actions =
                    bindings::collect_scope_actions(self.nodes, self.operators, self.source);
                let mut table = ExBindings {
                    scope: (self.make_scope)(self.instruments.clone(), root_span),
                    anchors: FxHashMap::with_hasher(FxBuildHasher),
                };
                table.apply_actions(&actions);
                table
            })
        })
    }

    /// Lazily build or borrow the alias-aware qualified-name lookup table.
    fn ensure_qualified(&self) -> &FxHashMap<ExSpanKey, ExQualifiedText> {
        self.qualified.get_or_init(|| {
            self.instruments.measure(ExTreePoint::Qualified.into(), || {
                qualified::collect_qualified_names(self.nodes, self.source)
            })
        })
    }
}

impl<I, F, S> SyntaxTreeServicePort for ExTreeReader<'_, '_, I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Node = ExNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = ExPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        ExNode(0_u32)
    }
    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        schemas::flat_facts(self.operators, node, self.flat_node(node))
    }
    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        schemas::flat_kind_bits(self.flat_node(node).kind())
    }
    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::flat_is_leaf(self.flat_node(node).kind())
    }
    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        schemas::flat_sibling_edges(self.flat_node(node).sibling_position())
    }
    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        tokens::operator_of(self.nodes, self.operators, self.tokens, node, self.source)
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

    #[inline]
    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        tokens::direct_tokens(
            DirectTokensQuery {
                nodes: self.nodes,
                operators: self.operators,
                tokens: self.tokens,
                comments: self.comment_spans,
                node,
                source: self.source,
                bom_len: self.bom_len,
                selection,
            },
            &mut out.0,
        );
    }

    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        match fast_facts::fast_fact_text(self.nodes, self.operators, node, self.source, property) {
            FastFactText::Name(ExNameText::Borrowed(s)) => {
                return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(s.0.as_bytes())));
            }
            FastFactText::Name(ExNameText::Owned(o)) => return Ok(SyntaxFactBytes::from(o.0)),
            FastFactText::Slice(t) => {
                return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(t.0.as_bytes())));
            }
            FastFactText::Absent => return Ok(SyntaxFactBytes::Absent),
            FastFactText::Delegate => {}
        }
        if property == SyntaxProperty::ExpressionKey {
            let mut buf = ExKeyBuffer(core::mem::take(&mut self.expr_key_scratch.borrow_mut().0));
            let hit = expr_key::write_expression_key(
                self.nodes,
                self.operators,
                node,
                self.source,
                &mut buf,
            );
            let outcome = if hit == Flag::Raised {
                SyntaxFactBytes::from(buf.0.as_str())
            } else {
                SyntaxFactBytes::Absent
            };
            schemas::restore_key_buffer(
                buf,
                ScratchCap(EXPR_KEY_SCRATCH_CAP),
                &mut self.expr_key_scratch.borrow_mut(),
            );
            return Ok(outcome);
        }
        if property == SyntaxProperty::QualifiedName {
            let flat = self.flat_node(node);
            if schemas::is_qualified_kind(flat.kind()) == Flag::Lowered {
                return Ok(SyntaxFactBytes::Absent);
            }
            return Ok(
                match self
                    .ensure_qualified()
                    .get(&ExSpanKey::from(schemas::flat_span(flat)))
                {
                    Some(name) => SyntaxFactBytes::Borrowed(ByteSlice::from(name.0.as_bytes())),
                    None => SyntaxFactBytes::Absent,
                },
            );
        }
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            return Ok(SyntaxFactBytes::Text(text));
        }
        Ok(SyntaxFactBytes::Absent)
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        let flat = self.flat_node(node);
        let span = schemas::flat_span(flat);
        if property == SyntaxProperty::QualifiedName {
            if schemas::is_qualified_kind(flat.kind()) == Flag::Lowered {
                return Ok(SyntaxValue::Absent);
            }
            let table = self.ensure_qualified();
            return match table.get(&ExSpanKey::from(span)) {
                Some(name) => Ok(SyntaxValue::Text(name.0.as_ref().into())),
                None => Ok(SyntaxValue::Absent),
            };
        }
        if matches!(
            property,
            SyntaxProperty::BindingId
                | SyntaxProperty::BindingKind
                | SyntaxProperty::BindingState
                | SyntaxProperty::BindingAccess
                | SyntaxProperty::BindingReads
                | SyntaxProperty::BindingValueReads
                | SyntaxProperty::BindingDepth
                | SyntaxProperty::BindingWrites
                | SyntaxProperty::BindingDeclaration
                | SyntaxProperty::ScopeId
        ) {
            return Ok(self.ensure_bindings().scope.query(span, property));
        }
        facts::node_fact(self.nodes, self.operators, node, self.source, property)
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
    #[inline]
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    #[inline]
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::supported(self.token_kinds, self.token_kinds)
    }
    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.token_kinds[kind]
    }
    fn comments(&self) -> &[RawComment] {
        if self.comment_spans.is_empty() {
            return &[];
        }
        self.comments.get_or_init(|| {
            let mut slot = self.comments_scratch.borrow_mut();
            match core::mem::replace(&mut *slot, CommentScratch::Taken) {
                CommentScratch::Available(buf) => {
                    self.instruments.measure(ExTreePoint::Comments.into(), || {
                        schemas::materialize_comments(self.comment_spans, self.source, buf);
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
    #[inline]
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
        let Some(&target_node) = table.anchors.get(&target_span) else {
            return NodeLookup::Absent;
        };
        NodeLookup::Found(target_node)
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
        let ExNode(_) = entry;
        Err(WalkError::Unsupported)
    }
}

impl<I, F, S, C> SyntaxTreeSessionServicePort for ExTreeSessionService<'_, I, F, S, C>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    C: TreeConsumerServicePort,
    Self: ExTreeSession<I, F, S>,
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
        let source_len = schemas::validate_source_len(bytes.len())?;
        let Ok(full_text) = core::str::from_utf8(bytes) else {
            self.consumer.syntax_diagnostic(ByteSpan {
                start: Offset(0_u32),
                end: source_len,
            });
            self.storage.parser.reset_storage();
            schemas::reset_storage(self.storage);
            return Ok(SyntaxAcceptance::Rejected);
        };
        let kit = &self.adapter.instruments;
        let summary = kit.measure(ExTreePoint::Parse.into(), || {
            self.storage
                .parser
                .parse(ParserSource::from(full_text))
                .map(|parsed| parsed.extra)
        });
        let summary = match summary {
            Ok(summary) => summary,
            Err(ParseError::Syntax { start, end, .. }) => {
                self.consumer.syntax_diagnostic(ByteSpan {
                    start: Offset(start),
                    end: Offset(end),
                });
                self.storage.parser.reset_storage();
                schemas::reset_storage(self.storage);
                return Ok(SyntaxAcceptance::Rejected);
            }
            Err(_) => {
                self.storage.parser.reset_storage();
                schemas::reset_storage(self.storage);
                return Err(WalkError::Library);
            }
        };

        let Ok(tree) = self.storage.parser.tree() else {
            self.storage.parser.reset_storage();
            schemas::reset_storage(self.storage);
            return Err(WalkError::Library);
        };
        let Ok(&root_node) = tree.root() else {
            self.storage.parser.reset_storage();
            schemas::reset_storage(self.storage);
            return Err(WalkError::Library);
        };
        let walk_result = {
            let view = <Self as ExTreeSession<I, F, S>>::Tree::from(ExTreeInput {
                nodes: tree.as_slice(),
                operators: self.storage.parser.operators(),
                root_node,
                tokens: self.storage.parser.tokens(),
                comment_spans: self.storage.parser.comment_spans(),
                token_kinds: schemas::token_kinds_mask(summary),
                source: ExSourceText(full_text),
                bom_len: BomWidth(u32::from(summary.bom_len)),
                instruments: kit,
                make_scope: &self.adapter.make_scope,
                comments: &mut self.storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        self.storage.parser.reset_storage();
        schemas::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}
