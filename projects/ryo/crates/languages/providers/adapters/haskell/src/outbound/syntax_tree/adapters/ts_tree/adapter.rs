//! Pure-Rust flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for Haskell.

mod session;
mod walk;

pub(crate) use self::walk::TsPreorderWalkService;
use super::passes::{bindings, expr_key, facts, qualified, tokens};
use super::schemas;
use super::types::{
    CommentScratch, FactMiss, HsBindings, HsFlatNode, HsNode, KeyBuffer, QualifiedText,
    ScopeAction, SourceText, SpanKey, TsParseView, TsTreeInput, TsTreeStorage,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{HaskellEdition, Settings};
use core::cell::{OnceCell, RefCell};
use core::marker::PhantomData;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, RefSpec, SemanticAnchorQuery,
    SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, KindMask,
    NodeFacts, NodeLookup, NodeOperator, ScopedDirective, SemanticEdge, SiblingEdges, SyntaxToken,
    TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree::service::{
    collect_file_tokens, collect_span_tokens,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, PointName, SyntaxProperty,
};
use ryo_parser_haskell::{HaskellCommentSpan, HaskellLexToken, HaskellNodeKind};

/// Exclusive measurement points owned by `ts_tree`.
enum TreePoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Lex and parse one Haskell file directly into flat preorder nodes.
    Parse,
    /// Lazily materialize file comments and pragmas on demand.
    Comments,
    /// Lazily resolve import-aware qualified names for the file.
    Qualified,
    /// Lazily build Haskell lexical scopes and bindings for the file.
    Bindings,
}

impl From<TreePoint> for PointName {
    fn from(point: TreePoint) -> Self {
        match point {
            TreePoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            TreePoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            TreePoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            TreePoint::Qualified => {
                concat!(module_path!(), stringify!(.), stringify!(qualified)).into()
            }
            TreePoint::Bindings => {
                concat!(module_path!(), stringify!(.), stringify!(bindings)).into()
            }
        }
    }
}

/// Local read-only syntax-tree view factory bound to one Haskell adapter.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax-tree view for one parsed Haskell file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Construct a borrowed read-only syntax-tree view over one validated flat Haskell tree.
    fn view<'ast>(&'ast self, parsed: TsParseView<'ast>) -> Self::View<'ast>;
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
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        match self.settings.edition() {
            HaskellEdition::Haskell98 => String::from("haskell:flat_rust:edition=Haskell98"),
            HaskellEdition::Haskell2010 => String::from("haskell:flat_rust:edition=Haskell2010"),
            HaskellEdition::Ghc2021 => String::from("haskell:flat_rust:edition=Ghc2021"),
            HaskellEdition::Ghc2024 => String::from("haskell:flat_rust:edition=Ghc2024"),
        }
    }
}

/// Bound per-worker session lending one borrowed `TsTreeReader` per Haskell file.
pub(super) struct TsTreeSessionService<'a, I, G, F, S, C> {
    /// Owning adapter with settings and instruments.
    adapter: &'a SyntaxTreeTsTreeAdapter<I, G, F, S>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable flat parser storage.
    storage: &'a mut TsTreeStorage,
}

impl<I, G, F, S> SyntaxTreeViewServicePort for SyntaxTreeTsTreeAdapter<I, G, F, S>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type View<'ast>
        = TsTreeReader<'ast, I, G, F, S>
    where
        Self: 'ast;

    #[inline]
    fn view<'ast>(&'ast self, parsed: TsParseView<'ast>) -> Self::View<'ast> {
        Self::View::from(TsTreeInput {
            nodes: parsed.nodes,
            tokens: parsed.tokens,
            comment_spans: parsed.comment_spans,
            token_kinds: parsed.token_kinds,
            source: parsed.source,
            source_len: parsed.source_len,
            nodes_port: &self.nodes,
            instruments: &self.instruments,
            scope_factory: &self.scope_factory,
            comments: parsed.comments,
            scope_marker: PhantomData,
        })
    }
}

impl<'a, I, G, F, S, C>
    From<(
        &'a SyntaxTreeTsTreeAdapter<I, G, F, S>,
        &'a mut C,
        &'a mut TsTreeStorage,
    )> for TsTreeSessionService<'a, I, G, F, S, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeTsTreeAdapter<I, G, F, S>,
            &'a mut C,
            &'a mut TsTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

/// Read-only pure language-fact view over one validated `&'ast [HsFlatNode]` slice.
pub(super) struct TsTreeReader<'ast, I, G, F, S>
where
    S: LexicalScopeServicePort,
{
    /// Validated contiguous 16-byte flat preorder Haskell AST nodes.
    nodes: &'ast [HsFlatNode],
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

impl<'ast, I, G, F, S> From<TsTreeInput<'ast, I, G, F, S>> for TsTreeReader<'ast, I, G, F, S>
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

impl<'ast, I, G, F, S> TsTreeReader<'ast, I, G, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    /// Borrow the validated flat preorder node slice for linear-array preorder walking.
    #[inline]
    pub(super) const fn flat_nodes(&self) -> &'ast [HsFlatNode] {
        self.nodes
    }

    /// Build `NodeFacts` directly from a validated `HsFlatNode` and its index.
    #[inline]
    pub(super) fn facts_of(&self, node: HsNode, flat: HsFlatNode) -> NodeFacts {
        NodeFacts {
            kind: schemas::flat_kind_bits(flat.kind()),
            field: schemas::flat_field_code(flat.field()),
            tag: tokens::operator_tag(self.nodes, node, self.source),
            span: schemas::flat_span(flat),
        }
    }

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
                        ScopeAction::RecordNodeScope(span) => {
                            scope.record_node_scope(span);
                        }
                        ScopeAction::Declare {
                            name,
                            category,
                            decl_span,
                            node_span,
                            anchor,
                        } => {
                            scope.record_node_scope(decl_span);
                            if let DeclOutcome::Primary(_) = scope.declare(DeclSpec {
                                namespace: bindings::HS_NAMESPACE,
                                name: NameText::from(name),
                                kind: NameText::from(category),
                                decl_span,
                                node_span,
                                placement: DeclPlacement::CurrentScope,
                            }) {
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
                                match scope.record_ref(RefSpec {
                                    namespace: bindings::HS_NAMESPACE,
                                    name: NameText::from(name),
                                    span,
                                    access: BindingAccess::Read,
                                    builtin,
                                }) {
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

impl<I, G, F, S> SyntaxTreeServicePort for TsTreeReader<'_, I, G, F, S>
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
        self.facts_of(node, flat)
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
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        schemas::push_children(self.nodes, node, out);
    }

    #[inline]
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        schemas::push_field_children(self.nodes, node, field, out);
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        schemas::find_field_child(self.nodes, node, field)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        tokens::push_node_tokens(
            self.nodes,
            self.tokens,
            self.comment_spans,
            node,
            selection,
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
                match facts::static_name_str(self.nodes, node, self.source) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::StringRaw {
            return Ok(match facts::string_raw_str(self.nodes, node, self.source) {
                Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
            });
        }
        if property == SyntaxProperty::NumericDigits {
            return Ok(
                match facts::numeric_digits_str(self.nodes, node, self.source) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::ExpressionKey {
            return Ok(expr_key::with_expression_key_bytes(
                self.nodes,
                node,
                self.source,
                &self.expr_key_scratch,
                inspect,
            ));
        }
        if property == SyntaxProperty::QualifiedName {
            let flat = schemas::require_node(self.nodes, node);
            if !matches!(
                flat.kind(),
                HaskellNodeKind::Variable
                    | HaskellNodeKind::Constructor
                    | HaskellNodeKind::Operator
                    | HaskellNodeKind::ConstructorOperator
                    | HaskellNodeKind::Qualified
            ) {
                return Ok(FactBytesMatch::Absent);
            }
            let span = schemas::flat_span(flat);
            return Ok(self
                .ensure_qualified()
                .get(&SpanKey::from(span))
                .map_or(FactBytesMatch::Absent, |name| {
                    FactBytesMatch::Found(inspect(name.0.as_bytes()))
                }));
        }
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            Ok(FactBytesMatch::Found(inspect(text.as_bytes())))
        } else {
            Ok(FactBytesMatch::Absent)
        }
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        let flat = schemas::require_node(self.nodes, node);
        let span = schemas::flat_span(flat);
        if property == SyntaxProperty::QualifiedName {
            if !matches!(
                flat.kind(),
                HaskellNodeKind::Variable
                    | HaskellNodeKind::Constructor
                    | HaskellNodeKind::Operator
                    | HaskellNodeKind::ConstructorOperator
                    | HaskellNodeKind::Qualified
            ) {
                return Ok(SyntaxValue::Absent);
            }
            return Ok(self
                .ensure_qualified()
                .get(&SpanKey::from(span))
                .map_or(SyntaxValue::Absent, |name| {
                    SyntaxValue::Text(name.0.as_ref().into())
                }));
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

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.reserve(0_usize);
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        schemas::flat_kind_bits(schemas::require_node(self.nodes, node).kind())
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        collect_span_tokens(self, node, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        collect_file_tokens(self, selection, out);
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

    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>) {
        out.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        out.clear();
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
        table
            .anchors
            .get(&target_span)
            .copied()
            .map_or(NodeLookup::Absent, NodeLookup::Found)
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
        let HsNode(_) = entry;
        Err(WalkError::Unsupported)
    }
}
