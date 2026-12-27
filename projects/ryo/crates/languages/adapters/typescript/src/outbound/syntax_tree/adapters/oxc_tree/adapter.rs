//! Zero-shadow-tree Oxc adapter lending native arena nodes through `SyntaxTreeServicePort`.

mod query_facts;

use super::passes::{
    children, facts, flow, semantics_locate, single_child, tokens, walk::OxcPreorderWalkService,
};
use super::schemas;
use super::types::{
    AccessCounts, CachedPattern, EarlySemantic, EarlySyntaxCheck, ImportCache, LazySemantic,
    NativeLookup, NodeIdx, NodeKey, OxcExpressionEffect, OxcNode, OxcTreeInput, OxcTreePoint,
    OxcTreeStorage, OxcViewSpec, ScopingRef, SemanticEdgeQuery, SourceText, TokenScratch,
};
use crate::domain::syntax::types::{Dialect, Kind};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use oxc_allocator::{Address, Allocator};
use oxc_parser::{Parser, ParserReturn};
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FieldChild, KindMask, NodeFacts, NodeLookup, NodeOperator,
    SemanticEdge, SiblingEdges, SyntaxToken, TokenKindMasks, TokenSelection,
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
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use std::cell::RefCell;

/// Internal view-binding contract mapping `OxcTreeSessionService` to its borrowed tree view.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;

    /// Bind one parsed Oxc program into the session's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&self, spec: OxcViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast;
}

/// Zero-shadow-tree Oxc syntax-tree outbound adapter.
#[derive(Clone)]
pub(super) struct SyntaxTreeOxcTreeAdapter<I, D> {
    /// Disjoint recorder supplied by the composition root.
    instruments: I,
    /// Numeric literal exactness decoder supplied by the composition root.
    decoder: D,
}

impl<I, D> SyntaxTreeOxcTreeAdapter<I, D> {
    /// Bind instruments and decoder once at adapter construction.
    pub(super) const fn new(instruments: I, decoder: D) -> Self {
        Self {
            instruments,
            decoder,
        }
    }
}

impl<I, D> SyntaxTreeOutboundPort for SyntaxTreeOxcTreeAdapter<I, D>
where
    I: Instruments,
    D: DecodedServicePort + Send + Sync + 'static,
{
    type Storage = OxcTreeStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(OxcTreePoint::Storage.into(), || OxcTreeStorage {
                allocator: Allocator::default(),
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        String::from("typescript:oxc_tree")
    }

    fn dialect(&self, file: NameText<'_>) -> Result<Dialect, WalkError> {
        self.instruments
            .measure(OxcTreePoint::Dialect.into(), || schemas::dialect_of(file))
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = OxcTreeSessionService<'a, I, D, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable Oxc arena.
pub(super) struct OxcTreeSessionService<'a, I, D, C> {
    /// Owning adapter.
    adapter: &'a SyntaxTreeOxcTreeAdapter<I, D>,
    /// Engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable Oxc arena storage.
    storage: &'a mut OxcTreeStorage,
}

impl<'a, I, D, C>
    From<(
        &'a SyntaxTreeOxcTreeAdapter<I, D>,
        &'a mut C,
        &'a mut OxcTreeStorage,
    )> for OxcTreeSessionService<'a, I, D, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeOxcTreeAdapter<I, D>,
            &'a mut C,
            &'a mut OxcTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

impl<'a, I, D, C> SyntaxTreeViewServicePort<'a> for OxcTreeSessionService<'a, I, D, C>
where
    I: Instruments,
    D: DecodedServicePort,
{
    type View<'ast>
        = OxcTreeReader<'ast, I, D>
    where
        'a: 'ast;

    fn view<'ast>(&self, spec: OxcViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(OxcTreeInput {
            parsed: spec.parsed,
            early_semantic: spec.early_semantic,
            arena: spec.arena,
            source: spec.source,
            source_len: spec.source_len,
            instruments: &self.adapter.instruments,
            decoder: &self.adapter.decoder,
        })
    }
}

impl<I, D, C> SyntaxTreeSessionServicePort for OxcTreeSessionService<'_, I, D, C>
where
    I: Instruments,
    D: DecodedServicePort + Send + Sync + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let result = (|| {
            let Ok(text) = str::from_utf8(source.into()) else {
                return Err(WalkError::Rejected);
            };
            let dialect = self.adapter.dialect(file)?;
            let source_type = schemas::source_type_of(dialect)?;
            let Ok(source_bytes) = u32::try_from(text.len()) else {
                return Err(WalkError::Library);
            };
            let source_len = Offset::from(source_bytes);
            let parse_token = self.adapter.instruments.enter(OxcTreePoint::Parse.into());
            let parsed = Parser::new(&self.storage.allocator, text, source_type)
                .with_options(schemas::parse_options())
                .parse();
            self.adapter.instruments.leave(parse_token, &[]);
            if parsed.panicked || !parsed.diagnostics.is_empty() {
                let mut spans = Vec::with_capacity(parsed.diagnostics.len());
                facts::collect_parse_diagnostics(&parsed, &mut spans);
                for span in spans {
                    self.consumer.syntax_diagnostic(span);
                }
                return Err(WalkError::Rejected);
            }
            let mut early_spans = Vec::new();
            let early_semantic =
                if parsed.program.body.is_empty() && parsed.program.directives.is_empty() {
                    EarlySemantic::Empty
                } else {
                    let early_tok = self
                        .adapter
                        .instruments
                        .enter(OxcTreePoint::EarlyErrors.into());
                    let check = facts::collect_semantic_diagnostics(
                        &parsed.program,
                        source_len,
                        &mut early_spans,
                    );
                    let counts = facts::early_semantic_counts(&check);
                    self.adapter.instruments.leave(early_tok, &counts);
                    match check {
                        EarlySyntaxCheck::Empty => EarlySemantic::Empty,
                        EarlySyntaxCheck::Accepted(sem) => EarlySemantic::Scoping(sem),
                        EarlySyntaxCheck::Rejected => {
                            for span in early_spans {
                                self.consumer.syntax_diagnostic(span);
                            }
                            return Err(WalkError::Rejected);
                        }
                    }
                };
            let tree = self.view(OxcViewSpec {
                parsed: &parsed,
                early_semantic,
                arena: &self.storage.allocator,
                source: SourceText(text),
                source_len,
            });
            C::Walk::from((&mut *self.consumer, &tree)).run()?;
            Ok(SyntaxAcceptance::Accepted)
        })();
        facts::reset_arena(&mut self.storage.allocator);
        result
    }
}

/// Borrowed read-only `SyntaxTreeServicePort` over one live Oxc `ParserReturn`.
pub(super) struct OxcTreeReader<'ast, I, D> {
    /// Parsed Oxc program and optional tokens.
    parsed: &'ast ParserReturn<'ast>,
    /// Lightweight `Scoping`-only semantic model retained from `EarlyErrors`, dropped before any full build.
    early_semantic: RefCell<EarlySemantic<'ast>>,
    /// Memoized per-symbol read/write totals for `early_semantic`.
    early_counts: RefCell<AccessCounts>,
    /// Live Oxc arena (used for regex ASTs when queried).
    arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length.
    source_len: Offset,
    /// Disjoint recorder.
    instruments: &'ast I,
    /// Numeric literal exactness decoder.
    decoder: &'ast D,
    /// Lazy raw comment table (`OnceCell`).
    comments: OnceCell<Vec<RawComment>>,
    /// Lazy bitset of lexical token kinds present in `parsed.tokens` + comments (`OnceCell`).
    token_kinds: OnceCell<KindMask>,
    /// Single lazy semantic + CFG model built at most once on demand.
    semantic: OnceCell<LazySemantic<'ast>>,
    /// Lazily built ES import target table keyed by Oxc `SymbolId` for `SyntaxProperty::QualifiedName`.
    imports: RefCell<ImportCache>,
    /// Bounded reusable UTF-8 scratch buffer for `QualifiedName` materialization.
    qname_scratch: RefCell<String>,
    /// Per-region lazy projected `FlowRegion` cache keyed by entry `NodeIdx`.
    flow_regions: RefCell<FxHashMap<NodeIdx, FlowRegion>>,
    /// Per-node parsed regular-expression cache keyed by `(AstType, Address)`.
    regex_cache: RefCell<FxHashMap<NodeKey, CachedPattern>>,
    /// Memoized `ExpressionPure` verdicts keyed by arena address.
    pure_cache: RefCell<FxHashMap<Address, OxcExpressionEffect>>,
    /// Reusable scratch buffer for `expression_key` / `expression_effect` walks.
    expr_scratch: RefCell<Vec<OxcNode<'ast>>>,
    /// Reusable scratch buffers for `push_node_tokens`.
    token_scratch: RefCell<TokenScratch<'ast>>,
    /// Per-file memoized target cache for `semantic_edge` span descent.
    locate_cache: RefCell<semantics_locate::LocateCache<'ast>>,
}

impl<'ast, I, D> From<OxcTreeInput<'ast, I, D>> for OxcTreeReader<'ast, I, D> {
    fn from(input: OxcTreeInput<'ast, I, D>) -> Self {
        Self {
            parsed: input.parsed,
            early_semantic: RefCell::new(input.early_semantic),
            early_counts: RefCell::new(AccessCounts {
                reads: Vec::new(),
                writes: Vec::new(),
            }),
            arena: input.arena,
            source: input.source,
            source_len: input.source_len,
            instruments: input.instruments,
            decoder: input.decoder,
            comments: OnceCell::new(),
            token_kinds: OnceCell::new(),
            semantic: OnceCell::new(),
            imports: RefCell::new(ImportCache::Unbuilt),
            qname_scratch: RefCell::new(String::new()),
            flow_regions: RefCell::new(FxHashMap::default()),
            regex_cache: RefCell::new(FxHashMap::default()),
            pure_cache: RefCell::new(FxHashMap::default()),
            expr_scratch: RefCell::new(Vec::new()),
            token_scratch: RefCell::new(TokenScratch {
                child_nodes: Vec::new(),
                child_spans: Vec::new(),
                contexts: Vec::new(),
                trivia: Vec::new(),
            }),
            locate_cache: RefCell::new(semantics_locate::LocateCache::empty()),
        }
    }
}

/// Read-only `OxcTreeReader` source-length accessor used by `OxcPreorderWalkService`.
impl<I, D> OxcTreeReader<'_, I, D> {
    /// Total source byte length for the active file.
    #[inline]
    pub(super) const fn source_len(&self) -> Offset {
        self.source_len
    }
}

impl<'ast, I, D> SyntaxTreeServicePort for OxcTreeReader<'ast, I, D>
where
    I: Instruments,
    D: DecodedServicePort,
{
    type Node = OxcNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = OxcPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        schemas::root_node(&self.parsed.program, self.source_len)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        facts::node_facts_of(node)
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        crate::domain::syntax::types::kind_bits(Kind::Node(node.node))
    }

    #[inline]
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch<R>, WalkError>
    {
        use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
        if property == SyntaxProperty::StaticName {
            return Ok(facts::with_static_name_fact_bytes(
                self.source,
                node,
                inspect,
            ));
        }
        if property == SyntaxProperty::QualifiedName {
            return Ok(self.with_qualified_name_bytes(node, inspect));
        }
        match self.query_fact(node, property)? {
            SyntaxValue::Text(text) => Ok(FactBytesMatch::Found(inspect(text.as_bytes()))),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Ok(FactBytesMatch::Absent),
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        node.leaf
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        node.sib_edges
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        schemas::node_operator(node.kind, self.source.0)
    }

    #[inline]
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        children::push_children(node, self.source_len, out);
    }

    #[inline]
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        children::push_field_children(node, field, self.source_len, out);
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        single_child::single_field_child(node, field, self.source_len)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let mut scratch = self.token_scratch.borrow_mut();
        tokens::push_node_tokens(
            self.parsed,
            self.source,
            self.source_len,
            node,
            selection,
            &mut scratch,
            out,
        );
    }

    #[inline]
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.query_fact(node, property)
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::property_supported(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        if owner.span == token.span {
            return self.query_fact(owner, property);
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
        collect_span_tokens(self, node, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        collect_file_tokens(self, selection, out);
    }

    #[inline]
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    #[inline]
    fn token_kind_masks(&self) -> TokenKindMasks {
        let present = *self.token_kinds.get_or_init(|| {
            facts::build_token_kind_mask(self.parsed, self.source, self.source_len)
        });
        TokenKindMasks::supported(present, present)
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        let mask = self.token_kinds.get_or_init(|| {
            facts::build_token_kind_mask(self.parsed, self.source, self.source_len)
        });
        mask[kind]
    }

    fn comments(&self) -> &[RawComment] {
        if self.parsed.program.comments.is_empty() {
            return &[];
        }
        self.comments
            .get_or_init(|| {
                self.instruments.measure(OxcTreePoint::Comments.into(), || {
                    self.parsed
                        .program
                        .comments
                        .iter()
                        .map(|comment| schemas::raw_comment(comment, self.source.0))
                        .collect()
                })
            })
            .as_slice()
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            return NodeLookup::Absent;
        };
        let mut ignored = Vec::new();
        self.with_scoping(|scoping_ref| {
            let ScopingRef::Present(scoping) = scoping_ref else {
                return NodeLookup::Absent;
            };
            let mut cache = self.locate_cache.borrow_mut();
            semantics_locate::resolve_and_locate_edge(
                scoping,
                SemanticEdgeQuery {
                    root: self.root(),
                    source_len: self.source_len,
                    edge,
                    track_ancestors: Flag::Lowered,
                },
                native,
                &mut ignored,
                &mut cache,
            )
        })
    }

    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            return NodeLookup::Absent;
        };
        self.with_scoping(|scoping_ref| {
            let ScopingRef::Present(scoping) = scoping_ref else {
                return NodeLookup::Absent;
            };
            let mut cache = self.locate_cache.borrow_mut();
            semantics_locate::resolve_and_locate_edge(
                scoping,
                SemanticEdgeQuery {
                    root: self.root(),
                    source_len: self.source_len,
                    edge,
                    track_ancestors: Flag::Raised,
                },
                native,
                ancestors,
                &mut cache,
            )
        })
    }

    #[inline]
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let NativeLookup::Native(native) = facts::native_kind(entry.kind) else {
            return Err(WalkError::Library);
        };
        let sem = self.ensure_semantic();
        let Ok(owner_id) = facts::resolve_node_id(sem, native) else {
            return Err(WalkError::Library);
        };
        let key = NodeIdx(owner_id.index());
        if let Some(cached) = self.flow_regions.borrow().get(&key) {
            return Ok(cached.clone());
        }
        let entry_blk = sem.semantic.nodes().cfg_id(owner_id);
        let built = self.instruments.measure(OxcTreePoint::Flow.into(), || {
            flow::build_flow_region(&sem.semantic, owner_id, entry_blk)
        })?;
        drop(self.flow_regions.borrow_mut().insert(key, built.clone()));
        Ok(built)
    }
}
