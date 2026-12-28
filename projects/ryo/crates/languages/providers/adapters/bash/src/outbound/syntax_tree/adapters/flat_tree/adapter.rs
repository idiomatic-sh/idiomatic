//! Zero-copy pure-Rust flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for Bash.

mod scope_bindings;

use super::passes::{bindings, expr_key, facts, parser, tokens, walk::FlatPreorderWalkService};
use super::schemas;
use super::types::{
    BashBindings, BashNode, CommentScratch, CommentSpan, FactMiss, FlatBashNode, FlatParseView,
    FlatToken, FlatTreeInput, FlatTreeStorage, ParseFailure, SourceText,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{BashVersion, Settings};
use core::cell::{OnceCell, RefCell};
use core::marker::PhantomData;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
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
use ryo_language::walk::concepts::syntax_tree::service::{
    collect_file_tokens, collect_span_tokens,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, PointName,
    SyntaxAcceptance, SyntaxProperty,
};

/// Exclusive measurement points owned by `flat_tree`.
enum TreePoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one Bash file via the pure-Rust iterative flat-preorder parser.
    Parse,
    /// Lazily materialize file comments on demand.
    Comments,
    /// Lazily build Bash scopes and variable/function bindings for the file.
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
            TreePoint::Bindings => {
                concat!(module_path!(), stringify!(.), stringify!(bindings)).into()
            }
        }
    }
}

/// Local read-only syntax-tree view factory bound to one Bash adapter.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax-tree view for one parsed Bash file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Construct a borrowed read-only syntax-tree view over one validated flat Bash tree.
    fn view<'ast>(&'ast self, parsed: FlatParseView<'ast>) -> Self::View<'ast>;
}

/// Pure-Rust flat-preorder Bash syntax-tree adapter (zero C FFI, O(1) stack).
pub(super) struct SyntaxTreeFlatAdapter<I, G, F, S> {
    /// Configured Bash language settings.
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

impl<I: Clone, G: Clone, F: Clone, S> Clone for SyntaxTreeFlatAdapter<I, G, F, S> {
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

impl<I, G, F, S> SyntaxTreeFlatAdapter<I, G, F, S>
where
    I: Instruments,
{
    /// Bind the adapter to Bash settings, instruments, field-code service, and scope factory.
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

impl<I, G, F, S> SyntaxTreeOutboundPort for SyntaxTreeFlatAdapter<I, G, F, S>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Storage = FlatTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FlatTreeSessionService<'a, I, G, F, S, C>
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
        match self.settings.version() {
            BashVersion::Bash3 => String::from("bash:flat_tree:version=Bash3"),
            BashVersion::Bash4 => String::from("bash:flat_tree:version=Bash4"),
            BashVersion::Bash5 => String::from("bash:flat_tree:version=Bash5"),
        }
    }
}

/// Bound per-worker session lending one borrowed `FlatTreeReader` per Bash file.
pub(super) struct FlatTreeSessionService<'a, I, G, F, S, C> {
    /// Owning adapter with settings and instruments.
    adapter: &'a SyntaxTreeFlatAdapter<I, G, F, S>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable pure-Rust parser and flat-AST storage.
    storage: &'a mut FlatTreeStorage,
}

impl<I, G, F, S> SyntaxTreeViewServicePort for SyntaxTreeFlatAdapter<I, G, F, S>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type View<'ast>
        = FlatTreeReader<'ast, I, F, S>
    where
        Self: 'ast;

    #[inline]
    fn view<'ast>(&'ast self, parsed: FlatParseView<'ast>) -> Self::View<'ast> {
        Self::View::from(FlatTreeInput {
            nodes: parsed.nodes,
            tokens: parsed.tokens,
            comment_spans: parsed.comment_spans,
            token_kinds: parsed.token_kinds,
            source: parsed.source,
            source_len: parsed.source_len,
            instruments: &self.instruments,
            scope_factory: &self.scope_factory,
            comments: parsed.comments,
            scope_marker: PhantomData,
        })
    }
}

impl<'a, I, G, F, S, C>
    From<(
        &'a SyntaxTreeFlatAdapter<I, G, F, S>,
        &'a mut C,
        &'a mut FlatTreeStorage,
    )> for FlatTreeSessionService<'a, I, G, F, S, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeFlatAdapter<I, G, F, S>,
            &'a mut C,
            &'a mut FlatTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

/// Read-only pure language-fact view over one validated flat preorder Bash AST slice.
pub(super) struct FlatTreeReader<'ast, I, F, S>
where
    S: LexicalScopeServicePort,
{
    /// Validated flat preorder Bash AST nodes.
    nodes: &'ast [FlatBashNode],
    /// Direct lexical tokens in source byte order.
    tokens: &'ast [FlatToken],
    /// `#` comment spans captured during parsing.
    comment_spans: &'ast [CommentSpan],
    /// Exact bitset of lexical token kinds present in the file.
    token_kinds: KindMask,
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length for root span.
    source_len: Offset,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Shared lexical scope service factory closure.
    scope_factory: &'ast F,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily built Bash scope and variable/function binding table with O(1) anchors.
    bindings: OnceCell<BashBindings<S>>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<String>,
}

impl<'ast, I, F, S> From<FlatTreeInput<'ast, I, F, S>> for FlatTreeReader<'ast, I, F, S>
where
    S: LexicalScopeServicePort,
{
    fn from(input: FlatTreeInput<'ast, I, F, S>) -> Self {
        Self {
            nodes: input.nodes,
            tokens: input.tokens,
            comment_spans: input.comment_spans,
            token_kinds: input.token_kinds,
            source: input.source,
            source_len: input.source_len,
            instruments: input.instruments,
            scope_factory: input.scope_factory,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            bindings: OnceCell::new(),
            expr_key_scratch: RefCell::new(String::new()),
        }
    }
}

impl<'ast, I, F, S> FlatTreeReader<'ast, I, F, S>
where
    S: LexicalScopeServicePort,
{
    /// Borrow the flat preorder Bash AST node slice.
    #[inline]
    pub(super) const fn nodes(&self) -> &'ast [FlatBashNode] {
        self.nodes
    }

    /// Build `NodeFacts` for an already-fetched `FlatBashNode`.
    #[inline]
    pub(super) fn facts_of(&self, flat: FlatBashNode) -> NodeFacts {
        NodeFacts {
            kind: schemas::node_kind_bits(flat.kind),
            field: FieldCode::from(flat.field),
            tag: schemas::operator_tag(flat),
            span: schemas::flat_span(flat, self.source_len),
        }
    }
}

impl<I, F, S> SyntaxTreeServicePort for FlatTreeReader<'_, I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    type Node = BashNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FlatPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        BashNode(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.facts_of(schemas::require_node(self.nodes, node))
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::is_leaf(schemas::require_node(self.nodes, node).kind)
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        schemas::require_node(self.nodes, node).edges
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        schemas::node_operator(schemas::require_node(self.nodes, node))
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let flat = schemas::require_node(self.nodes, node);
        if schemas::is_leaf(flat.kind) == Flag::Raised {
            return;
        }
        let Some(mut child) = node.0.checked_add(1_u32) else {
            return;
        };
        while child < flat.subtree_end {
            out.push(BashNode(child));
            child = schemas::require_node(self.nodes, BashNode(child)).subtree_end;
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let flat = schemas::require_node(self.nodes, node);
        if schemas::is_leaf(flat.kind) == Flag::Raised {
            return;
        }
        let Some(mut child) = node.0.checked_add(1_u32) else {
            return;
        };
        while child < flat.subtree_end {
            let cflat = schemas::require_node(self.nodes, BashNode(child));
            if FieldCode::from(cflat.field) == field {
                out.push(BashNode(child));
            }
            child = cflat.subtree_end;
        }
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        schemas::field_child(self.nodes, node, field)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        tokens::push_node_tokens(
            self.nodes,
            self.tokens,
            node,
            self.source_len,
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
                self.tokens,
                node,
                self.source,
                &self.expr_key_scratch,
                inspect,
            ));
        }
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            Ok(FactBytesMatch::Found(inspect(text.as_bytes())))
        } else {
            Ok(FactBytesMatch::Absent)
        }
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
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
            let span = schemas::flat_span(schemas::require_node(self.nodes, node), self.source_len);
            return Ok(self.ensure_bindings().scope.query(span, property));
        }
        facts::node_fact(self.nodes, self.tokens, node, self.source, property)
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_token_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let owner_span =
            schemas::flat_span(schemas::require_node(self.nodes, owner), self.source_len);
        if owner_span == token.span {
            return self.fact(owner, property);
        }
        Ok(SyntaxValue::Absent)
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        schemas::node_kind_bits(schemas::require_node(self.nodes, node).kind)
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
                        schemas::collect_comments_into(self.comment_spans, self.source, buf)
                    })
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
        schemas::logical_line_end(self.source, offset)
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let BashNode { .. } = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let table = self.ensure_bindings();
        let AnchorSpan::Found(target_span) = table.scope.semantic_anchor(SemanticAnchorQuery {
            span: schemas::flat_span(schemas::require_node(self.nodes, node), self.source_len),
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
}

impl<I, G, F, S, C> SyntaxTreeSessionServicePort for FlatTreeSessionService<'_, I, G, F, S, C>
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
        let version = self.adapter.settings.version();
        let bytes = <&[u8]>::from(source);
        let source_len = schemas::validate_source_len(bytes.len())?;
        let Ok(text) = str::from_utf8(bytes) else {
            schemas::reset_storage(self.storage);
            return Ok(SyntaxAcceptance::Rejected);
        };
        let root_field = self.adapter.nodes.field_code(Field::None);
        debug_assert_eq!(
            root_field,
            FieldCode::NO_FIELD,
            "root field code must equal FieldCode::NO_FIELD"
        );
        schemas::reset_storage(self.storage);
        let parse_res = self
            .adapter
            .instruments
            .measure(TreePoint::Parse.into(), || {
                parser::parse_into(text, version, self.storage)
            });
        let token_kinds = match parse_res {
            Ok(mask) => mask,
            Err(ParseFailure::Syntax(err_span)) => {
                self.storage.diagnostics.push(err_span);
                for span in &self.storage.diagnostics {
                    self.consumer.syntax_diagnostic(*span);
                }
                schemas::reset_storage(self.storage);
                return Ok(SyntaxAcceptance::Rejected);
            }
            Err(ParseFailure::Library) => {
                schemas::reset_storage(self.storage);
                return Err(WalkError::Library);
            }
        };

        if let Err(err) = schemas::validate_flat_tree(
            &self.storage.nodes,
            &self.storage.tokens,
            &self.storage.comment_spans,
            SourceText(text),
        ) {
            schemas::reset_storage(self.storage);
            return Err(err);
        }

        let walk_result = {
            let view = self.adapter.view(FlatParseView {
                nodes: &self.storage.nodes,
                tokens: &self.storage.tokens,
                comment_spans: &self.storage.comment_spans,
                token_kinds,
                source: SourceText(text),
                source_len,
                comments: &mut self.storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        schemas::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}
