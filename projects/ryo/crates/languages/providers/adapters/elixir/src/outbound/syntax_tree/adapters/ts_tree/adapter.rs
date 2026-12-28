//! Pure-Rust zero-copy flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for Elixir.

use super::passes::bindings::ScopeBuilderServicePort;
use super::passes::tokens::DirectTokensQuery;
use super::passes::walk::ExPreorderWalkService;
use super::passes::{bindings, expr_key, facts, qualified, tokens};
use super::schemas;
use super::types::{
    CommentScratch, ExBindings, ExFactMiss, ExKeyBuffer, ExNode, ExQualifiedText, ExSourceText,
    ExSpanKey, ExTreeInput, ExTreePoint, ExTreeStorage,
};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use rustc_hash::FxHashMap;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort as _;
use ryo_language::walk::concepts::lexical_scope::schema::{AnchorSpan, SemanticAnchorQuery};
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, KindMask,
    NodeFacts, NodeLookup, NodeOperator, ScopedDirective, SemanticEdge, SiblingEdges, SyntaxToken,
    TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree::service as syntax_tree_service;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use ryo_parser::{FlatNode, ParseError, ParserSessionServicePort as _, ParserSource};
use ryo_parser_elixir::{
    ElixirCommentSpan, ElixirField, ElixirLexToken, ElixirNodeKind, ElixirOperator, ElixirParser,
    ElixirParserSession,
};

/// Local tree-reader selection wired by the adapter factory.
pub(super) trait ExTreeSession<I, F> {
    /// Borrowed read-only syntax-tree view for one parsed Elixir file.
    type Tree<'ast, 'a>: SyntaxTreeServicePort + From<ExTreeInput<'ast, 'a, I, F>>
    where
        'ast: 'a,
        I: 'a,
        F: 'a;
}

/// Pure-Rust zero-copy flat-preorder Elixir syntax-tree outbound adapter.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeTsTreeAdapter<I, F> {
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// Shared zero-sized factory producing per-file `LexicalScopeServicePort` instances.
    scope_factory: F,
}

impl<I, F> SyntaxTreeTsTreeAdapter<I, F>
where
    I: Instruments,
{
    /// Bind the adapter to instruments and lexical scope factory.
    pub(super) const fn new(instruments: I, scope_factory: F) -> Self {
        Self {
            instruments,
            scope_factory,
        }
    }
}

impl<I, F> SyntaxTreeOutboundPort for SyntaxTreeTsTreeAdapter<I, F>
where
    I: Instruments,
    F: ScopeBuilderServicePort<I>,
{
    type Storage = ExTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ExTreeSessionService<'a, I, F, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(ExTreePoint::Storage.into(), schemas::new_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        String::from("elixir:ts_tree")
    }
}

/// Bound per-worker session lending one borrowed `ExTreeReader` per Elixir file.
pub(super) struct ExTreeSessionService<'a, I, F, C> {
    /// Owning adapter carrying instruments and scope factory.
    adapter: &'a SyntaxTreeTsTreeAdapter<I, F>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable flat AST, token, draft, and bounded analysis scratch.
    storage: &'a mut ExTreeStorage,
}

impl<'a, I, F, C>
    From<(
        &'a SyntaxTreeTsTreeAdapter<I, F>,
        &'a mut C,
        &'a mut ExTreeStorage,
    )> for ExTreeSessionService<'a, I, F, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeTsTreeAdapter<I, F>,
            &'a mut C,
            &'a mut ExTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

/// Read-only pure language-fact view over one validated flat preorder `&[FlatNode<ElixirNodeKind, ElixirField>]`.
pub(super) struct ExTreeReader<'ast, 'a, I, F>
where
    F: ScopeBuilderServicePort<I>,
{
    /// Borrowed flat preorder Elixir AST nodes (guaranteed non-empty and structurally validated).
    nodes: &'ast [FlatNode<ElixirNodeKind, ElixirField>],
    /// Borrowed 1-to-1 operator tags aligned with `nodes`.
    operators: &'ast [ElixirOperator],
    /// Validated root `ElixirNodeKind::Source` at index `0`.
    root_node: FlatNode<ElixirNodeKind, ElixirField>,
    /// Borrowed pre-lexed Elixir tokens in byte order.
    tokens: &'ast [ElixirLexToken],
    /// Borrowed full-source `#` comment spans in byte order.
    comment_spans: &'ast [ElixirCommentSpan],
    /// Exact lexical token-kind bitset accumulated during lexing.
    token_kinds: KindMask,
    /// Validated full UTF-8 source text.
    source: ExSourceText<'ast>,
    /// Leading UTF-8 BOM byte width (`0` or `3`).
    bom_len: u32,
    /// Exclusive measurement kit.
    instruments: &'a I,
    /// Shared lexical scope service factory.
    scope_factory: &'a F,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized `#` comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily resolved alias-aware qualified names keyed by `ExSpanKey`.
    qualified: OnceCell<FxHashMap<ExSpanKey, ExQualifiedText>>,
    /// Lazily built Elixir lexical scope and binding table with O(1) anchors.
    bindings: OnceCell<ExBindings<F::Scope>>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<ExKeyBuffer>,
}

impl<'ast, 'a, I, F> From<ExTreeInput<'ast, 'a, I, F>> for ExTreeReader<'ast, 'a, I, F>
where
    F: ScopeBuilderServicePort<I>,
{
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
            scope_factory: input.scope_factory,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings: OnceCell::new(),
            expr_key_scratch: RefCell::new(ExKeyBuffer(String::new())),
        }
    }
}

impl<'ast, I, F> ExTreeReader<'ast, '_, I, F>
where
    I: Instruments,
    F: ScopeBuilderServicePort<I>,
{
    /// Borrow the flat preorder Elixir AST node slice.
    #[inline]
    pub(super) fn nodes(&self) -> &'ast [FlatNode<ElixirNodeKind, ElixirField>] {
        self.nodes
    }

    /// Resolve an `ExNode` handle to its validated [`FlatNode`], failing loudly if invalid.
    #[inline]
    fn flat_node(&self, node: ExNode) -> FlatNode<ElixirNodeKind, ElixirField> {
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

    /// Build `NodeFacts` for an already-fetched [`FlatNode`] at `node`.
    #[inline]
    pub(super) fn facts_of(
        &self,
        node: ExNode,
        flat: FlatNode<ElixirNodeKind, ElixirField>,
    ) -> NodeFacts {
        NodeFacts {
            kind: schemas::flat_kind_bits(flat.kind()),
            field: schemas::flat_field_code(flat.field()),
            tag: schemas::flat_operator_tag(schemas::node_op(self.operators, node)),
            span: schemas::flat_span(flat),
        }
    }

    /// Lazily build or borrow the shared lexical scope service and O(1) declaration anchors.
    fn ensure_bindings(&self) -> &ExBindings<F::Scope> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(ExTreePoint::Bindings.into(), || {
                let root_span = schemas::flat_span(self.root_node);
                let scope = self
                    .scope_factory
                    .create(self.instruments.clone(), root_span);
                bindings::collect_bindings(scope, self.nodes, self.operators, self.source)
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

impl<I, F> SyntaxTreeServicePort for ExTreeReader<'_, '_, I, F>
where
    I: Instruments,
    F: ScopeBuilderServicePort<I>,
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
        self.facts_of(node, self.flat_node(node))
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
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        let mut child = node.0.saturating_add(1_u32);
        while child < end {
            out.push(ExNode(child));
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            child = u32::from(cflat.subtree_end());
        }
    }

    #[inline]
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        let mut child = node.0.saturating_add(1_u32);
        while child < end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            if cflat.field().code() == field.0 {
                out.push(ExNode(child));
            }
            child = u32::from(cflat.subtree_end());
        }
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        schemas::find_field_child(self.nodes, node, field)
    }

    #[inline]
    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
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
            out,
        );
    }

    #[inline]
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        if property == SyntaxProperty::StaticName {
            return Ok(
                match facts::static_name_cow(self.nodes, self.operators, node, self.source) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(ExFactMiss::Inapplicable | ExFactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::StringRaw {
            return Ok(match facts::string_raw_str(self.nodes, node, self.source) {
                Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                Err(ExFactMiss::Inapplicable | ExFactMiss::Overflow) => FactBytesMatch::Absent,
            });
        }
        if property == SyntaxProperty::NumericDigits {
            return Ok(
                match facts::numeric_digits_str(self.nodes, node, self.source) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(ExFactMiss::Inapplicable | ExFactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::ExpressionKey {
            return Ok(expr_key::with_expression_key_bytes(
                self.nodes,
                self.operators,
                node,
                self.source,
                &self.expr_key_scratch,
                inspect,
            ));
        }
        if property == SyntaxProperty::QualifiedName {
            let flat = self.flat_node(node);
            if !matches!(
                flat.kind(),
                ElixirNodeKind::Alias
                    | ElixirNodeKind::Dot
                    | ElixirNodeKind::Call
                    | ElixirNodeKind::Identifier
            ) {
                return Ok(FactBytesMatch::Absent);
            }
            let span = schemas::flat_span(flat);
            let table = self.ensure_qualified();
            return match table.get(&ExSpanKey::from(span)) {
                Some(name) => Ok(FactBytesMatch::Found(inspect(name.0.as_bytes()))),
                None => Ok(FactBytesMatch::Absent),
            };
        }
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            Ok(FactBytesMatch::Found(inspect(text.as_bytes())))
        } else {
            Ok(FactBytesMatch::Absent)
        }
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        let flat = self.flat_node(node);
        let span = schemas::flat_span(flat);
        if property == SyntaxProperty::QualifiedName {
            if !matches!(
                flat.kind(),
                ElixirNodeKind::Alias
                    | ElixirNodeKind::Dot
                    | ElixirNodeKind::Call
                    | ElixirNodeKind::Identifier
            ) {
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

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        syntax_tree_service::collect_span_tokens(self, node, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        syntax_tree_service::collect_file_tokens(self, selection, out);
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

    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>) {
        out.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        out.clear();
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
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let NodeLookup::Found(target) = self.semantic_edge(node, edge) else {
            return NodeLookup::Absent;
        };
        bindings::push_ancestors(self.nodes, target, ancestors);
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

impl<I, F, C> SyntaxTreeSessionServicePort for ExTreeSessionService<'_, I, F, C>
where
    I: Instruments,
    F: ScopeBuilderServicePort<I>,
    C: TreeConsumerServicePort,
    Self: ExTreeSession<I, F>,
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
            schemas::reset_storage(self.storage);
            return Ok(SyntaxAcceptance::Rejected);
        };
        let kit = &self.adapter.instruments;
        let summary = kit.measure(ExTreePoint::Parse.into(), || {
            let mut session = ElixirParserSession::from((&ElixirParser, &mut self.storage.parser));
            match session.parse(ParserSource::from(full_text)) {
                Ok(parsed) => Ok(parsed.extra),
                Err(err) => Err(err),
            }
        });
        let summary = match summary {
            Ok(summary) => summary,
            Err(ParseError::Syntax { start, end, .. }) => {
                self.consumer.syntax_diagnostic(ByteSpan {
                    start: Offset(start),
                    end: Offset(end),
                });
                schemas::reset_storage(self.storage);
                return Ok(SyntaxAcceptance::Rejected);
            }
            Err(_) => {
                schemas::reset_storage(self.storage);
                return Err(WalkError::Library);
            }
        };

        let Ok(tree) = self.storage.parser.tree() else {
            schemas::reset_storage(self.storage);
            return Err(WalkError::Library);
        };
        let Ok(&root_node) = tree.root() else {
            schemas::reset_storage(self.storage);
            return Err(WalkError::Library);
        };
        let token_kinds = schemas::token_kinds_mask(summary);
        let bom_len = u32::from(summary.bom_len);

        let walk_result = {
            let view = <Self as ExTreeSession<I, F>>::Tree::from(ExTreeInput {
                nodes: tree.as_slice(),
                operators: self.storage.parser.operators(),
                root_node,
                tokens: self.storage.parser.tokens(),
                comment_spans: self.storage.parser.comment_spans(),
                token_kinds,
                source: ExSourceText(full_text),
                bom_len,
                instruments: kit,
                scope_factory: &self.adapter.scope_factory,
                comments: &mut self.storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        schemas::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}
