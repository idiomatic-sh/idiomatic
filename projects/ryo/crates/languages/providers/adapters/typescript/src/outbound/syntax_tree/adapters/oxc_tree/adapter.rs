//! Zero-shadow-tree Oxc adapter lending native arena nodes through `SyntaxTreeServicePort`.

mod query_facts;

use super::constants::{
    ACCESS_COUNTS_RETAIN_CAP, FLOW_REGIONS_RETAIN_CAP, PURE_CACHE_RETAIN_CAP,
    REGEX_CACHE_RETAIN_CAP, TEXT_SCRATCH_RETAIN_BYTES, TOKEN_SCRATCH_RETAIN_CAP,
};
use super::passes::{
    children, early_syntax, expressions, facts, flow, flow_reach_scan, semantics, semantics_locate,
    single_child, walk::OxcPreorderWalkService,
};
use super::schemas;
use super::types::{
    AccessCounts, CachedPattern, DeferredFacts, ImportTable, LazySemantic, NativeLookup, NodeIdx,
    NodeKey, OxcExpressionEffect, OxcNode, OxcTreeInput, OxcTreePoint, OxcTreeScratch,
    OxcTreeStorage, ScopingRef, SemanticEdgeQuery, SourceText, TokenScratch,
};
use crate::domain::syntax::types::{Dialect, Kind};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use oxc_allocator::{Address, Allocator};
use oxc_parser::{Parser, ParserReturn};
use oxc_semantic::Semantic;

/// Lazy `Scoping`-only semantic model built on first binding/edge query when no full model exists.
enum LazyScoping<'ast> {
    /// No scoping model has been constructed yet.
    Unbuilt,
    /// Lazily constructed `Scoping`-only `Semantic` (`with_build_nodes(false)`, `with_cfg(false)`).
    Built(Box<Semantic<'ast>>),
}

/// Per-file parse inputs passed to `SyntaxTreeViewServicePort::view`.
struct OxcViewSpec<'ast> {
    /// Parsed Oxc program and optional tokens.
    pub parsed: &'ast ParserReturn<'ast>,
    /// Live Oxc arena.
    pub arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    pub source: SourceText<'ast>,
    /// Source byte length.
    pub source_len: Offset,
    /// Sound absent-node bitmask fused into `early_syntax::collect`.
    pub absent_nodes: KindMask,
    /// Worker-local reusable non-`'ast` scratch buffers lent for this file walk.
    pub scratch: &'ast mut OxcTreeScratch,
}
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FieldChild, FileSemanticSummary, KindMask, NodeFacts,
    NodeLookup, NodeOperator, ScopedDirective, SemanticEdge, SemanticSummaryMask, SiblingEdges,
    SyntaxToken, TokenKindMasks, TokenSelection,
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

impl OxcTreeScratch {
    /// Construct empty worker-local scratch with zero eager heap allocations.
    fn new() -> Self {
        Self {
            text_scratch: String::new(),
            access_counts: AccessCounts {
                reads: Vec::new(),
                writes: Vec::new(),
            },
            child_spans: Vec::new(),
            contexts: Vec::new(),
            trivia: Vec::new(),
            pure_cache: FxHashMap::with_hasher(FxBuildHasher),
            regex_cache: FxHashMap::with_hasher(FxBuildHasher),
            flow_regions: FxHashMap::with_hasher(FxBuildHasher),
        }
    }

    /// Clear all per-file scratch buffers and shrink oversized capacities back to soft caps.
    fn reset_for_file(&mut self) {
        self.text_scratch.clear();
        if self.text_scratch.capacity() > TEXT_SCRATCH_RETAIN_BYTES {
            self.text_scratch.shrink_to(TEXT_SCRATCH_RETAIN_BYTES);
        }
        self.access_counts.reads.clear();
        if self.access_counts.reads.capacity() > ACCESS_COUNTS_RETAIN_CAP {
            self.access_counts.reads.shrink_to(ACCESS_COUNTS_RETAIN_CAP);
        }
        self.access_counts.writes.clear();
        if self.access_counts.writes.capacity() > ACCESS_COUNTS_RETAIN_CAP {
            self.access_counts
                .writes
                .shrink_to(ACCESS_COUNTS_RETAIN_CAP);
        }
        self.child_spans.clear();
        if self.child_spans.capacity() > TOKEN_SCRATCH_RETAIN_CAP {
            self.child_spans.shrink_to(TOKEN_SCRATCH_RETAIN_CAP);
        }
        self.contexts.clear();
        if self.contexts.capacity() > TOKEN_SCRATCH_RETAIN_CAP {
            self.contexts.shrink_to(TOKEN_SCRATCH_RETAIN_CAP);
        }
        self.trivia.clear();
        if self.trivia.capacity() > TOKEN_SCRATCH_RETAIN_CAP {
            self.trivia.shrink_to(TOKEN_SCRATCH_RETAIN_CAP);
        }
        self.pure_cache.clear();
        if self.pure_cache.capacity() > PURE_CACHE_RETAIN_CAP {
            self.pure_cache.shrink_to(PURE_CACHE_RETAIN_CAP);
        }
        self.regex_cache.clear();
        if self.regex_cache.capacity() > REGEX_CACHE_RETAIN_CAP {
            self.regex_cache.shrink_to(REGEX_CACHE_RETAIN_CAP);
        }
        self.flow_regions.clear();
        if self.flow_regions.capacity() > FLOW_REGIONS_RETAIN_CAP {
            self.flow_regions.shrink_to(FLOW_REGIONS_RETAIN_CAP);
        }
    }
}

/// Internal view-binding contract mapping `SyntaxTreeOxcTreeAdapter` to its borrowed tree view.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax tree implementation for one parsed file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Bind one parsed Oxc program into the adapter's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&'ast self, spec: OxcViewSpec<'ast>) -> Self::View<'ast>;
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
                scratch: OxcTreeScratch::new(),
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        // Older masks omitted nodes below computed keys in type syntax.
        String::from("typescript:oxc_tree:v2")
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

impl<I, D> SyntaxTreeViewServicePort for SyntaxTreeOxcTreeAdapter<I, D>
where
    I: Instruments,
    D: DecodedServicePort,
{
    type View<'ast>
        = OxcTreeReader<'ast, I, D>
    where
        Self: 'ast;

    fn view<'ast>(&'ast self, spec: OxcViewSpec<'ast>) -> Self::View<'ast> {
        Self::View::from(OxcTreeInput {
            parsed: spec.parsed,
            arena: spec.arena,
            source: spec.source,
            source_len: spec.source_len,
            absent_nodes: spec.absent_nodes,
            instruments: &self.instruments,
            decoder: &self.decoder,
            scratch: spec.scratch,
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
            if let facts::NestingCheck::ExceededAt(span) =
                facts::check_delimiter_nesting(SourceText(text))
            {
                self.consumer.syntax_diagnostic(span);
                return Ok(SyntaxAcceptance::Rejected);
            }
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
            let absent_nodes = early_syntax::collect(&parsed.program, &mut early_spans)?;
            if !early_spans.is_empty() {
                for span in early_spans {
                    self.consumer.syntax_diagnostic(span);
                }
                return Err(WalkError::Rejected);
            }
            self.storage.scratch.reset_for_file();
            let tree = self.adapter.view(OxcViewSpec {
                parsed: &parsed,
                arena: &self.storage.allocator,
                source: SourceText(text),
                source_len,
                absent_nodes,
                scratch: &mut self.storage.scratch,
            });
            C::Walk::from((&mut *self.consumer, &tree)).run()?;
            Ok(SyntaxAcceptance::Accepted)
        })();
        facts::reset_arena(&mut self.storage.allocator);
        self.storage.scratch.reset_for_file();
        result
    }
}

/// Borrowed read-only `SyntaxTreeServicePort` over one live Oxc `ParserReturn`.
pub(super) struct OxcTreeReader<'ast, I, D> {
    /// Parsed Oxc program and optional tokens.
    parsed: &'ast ParserReturn<'ast>,
    /// Lazily constructed `Scoping`-only semantic model, dropped before any full build.
    scoping: RefCell<LazyScoping<'ast>>,
    /// Memoized per-symbol read/write totals for the active `Scoping` (worker-local).
    access_counts: RefCell<&'ast mut AccessCounts>,
    /// Live Oxc arena (used for regex ASTs when queried).
    arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length.
    source_len: Offset,
    /// Sound absent-node bitmask fused into `early_syntax::collect`.
    absent_nodes: KindMask,
    /// Disjoint recorder.
    instruments: &'ast I,
    /// Numeric literal exactness decoder.
    decoder: &'ast D,
    /// Lazy raw comment table (`OnceCell`).
    comments: OnceCell<Vec<RawComment>>,
    /// Lazy bitset of lexical token kinds present in `parsed.tokens` + comments (`OnceCell`).
    token_kinds: OnceCell<KindMask>,
    /// Single lazy full semantic + CFG model built at most once on demand.
    semantic: OnceCell<LazySemantic<'ast>>,
    /// Lazily built pure-AST ES import target table for `QualifiedName` and `BindingKind`.
    imports: OnceCell<ImportTable<'ast>>,
    /// Reusable member-segment scratch buffer for `QualifiedName` extraction.
    qname_parts: RefCell<Vec<&'ast str>>,
    /// Bounded reusable worker-local UTF-8 scratch buffer (`QualifiedName`, `StaticName`, `BindingTarget`).
    text_scratch: RefCell<&'ast mut String>,
    /// Per-region lazy projected `FlowRegion` cache keyed by entry `NodeIdx` (worker-local).
    flow_regions: RefCell<&'ast mut FxHashMap<NodeIdx, FlowRegion>>,
    /// Lazily computed pure-AST reachability map for `SyntaxProperty::FlowReachable`.
    flow_reach: OnceCell<flow_reach_scan::ReachabilityMap>,
    /// Per-node parsed regular-expression cache keyed by `(AstType, Address)` (worker-local).
    regex_cache: RefCell<&'ast mut FxHashMap<NodeKey, CachedPattern>>,
    /// Memoized `ExpressionPure` verdicts keyed by arena address (worker-local).
    pure_cache: RefCell<&'ast mut FxHashMap<Address, OxcExpressionEffect>>,
    /// Reusable scratch buffer for `expression_key` / `expression_effect` walks.
    expr_scratch: RefCell<Vec<OxcNode<'ast>>>,
    /// Reusable explicit worklist stack for `expression_effect` walks.
    effect_stack: RefCell<Vec<expressions::EffectTask<'ast>>>,
    /// Reusable explicit worklist stack for `expression_key` walks.
    expr_key_stack: RefCell<Vec<expressions::HashTask<'ast>>>,
    /// Reusable scratch buffers for `push_node_tokens`.
    token_scratch: RefCell<TokenScratch<'ast>>,
    /// Per-file memoized target cache for `semantic_edge` span descent.
    locate_cache: RefCell<semantics_locate::LocateCache<'ast>>,
    /// Lazily computed sound file-level semantic summary bitmask (zero `oxc_cfg` builds).
    semantic_summary: OnceCell<SemanticSummaryMask>,
}

impl<'ast, I, D> From<OxcTreeInput<'ast, I, D>> for OxcTreeReader<'ast, I, D> {
    fn from(input: OxcTreeInput<'ast, I, D>) -> Self {
        Self {
            parsed: input.parsed,
            scoping: RefCell::new(LazyScoping::Unbuilt),
            access_counts: RefCell::new(&mut input.scratch.access_counts),
            arena: input.arena,
            source: input.source,
            source_len: input.source_len,
            absent_nodes: input.absent_nodes,
            instruments: input.instruments,
            decoder: input.decoder,
            comments: OnceCell::new(),
            token_kinds: OnceCell::new(),
            semantic: OnceCell::new(),
            imports: OnceCell::new(),
            qname_parts: RefCell::new(Vec::new()),
            text_scratch: RefCell::new(&mut input.scratch.text_scratch),
            flow_regions: RefCell::new(&mut input.scratch.flow_regions),
            flow_reach: OnceCell::new(),
            regex_cache: RefCell::new(&mut input.scratch.regex_cache),
            pure_cache: RefCell::new(&mut input.scratch.pure_cache),
            expr_scratch: RefCell::new(Vec::new()),
            effect_stack: RefCell::new(Vec::new()),
            expr_key_stack: RefCell::new(Vec::new()),
            token_scratch: RefCell::new(TokenScratch {
                child_nodes: Vec::new(),
                child_spans: &mut input.scratch.child_spans,
                contexts: &mut input.scratch.contexts,
                trivia: &mut input.scratch.trivia,
            }),
            locate_cache: RefCell::new(semantics_locate::LocateCache::empty()),
            semantic_summary: OnceCell::new(),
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
        facts::node_facts_of_resolved(node, self.source_len)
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
            return Ok(self.with_static_name_bytes(node, inspect));
        }
        if property == SyntaxProperty::QualifiedName {
            return Ok(self.with_qualified_name_bytes(node, inspect));
        }
        if property == SyntaxProperty::StringDecoded {
            return Ok(self.with_string_decoded_bytes(node, inspect));
        }
        if property == SyntaxProperty::ExpressionKey {
            return Ok(self.with_expression_key_bytes(node, inspect));
        }
        if property == SyntaxProperty::BindingKind {
            return Ok(self.with_binding_kind_bytes(node, inspect));
        }
        if property == SyntaxProperty::BindingTarget {
            return Ok(self.with_binding_target_bytes(node, inspect));
        }
        if property == SyntaxProperty::PatternFlags {
            return Ok(self.with_pattern_flags_bytes(node, inspect));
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

    fn tokens(&self, mut node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if node.facts_state == DeferredFacts::Deferred {
            node.span = facts::resolve_node_span(node, self.source_len);
            node.facts_state = DeferredFacts::Materialized;
        }
        let mut scratch = self.token_scratch.borrow_mut();
        scratch.push_node_tokens(
            self.parsed,
            self.source,
            self.source_len,
            node,
            selection,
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
        if facts::resolve_node_span(owner, self.source_len) == token.span {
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
        AbsentNodeMask::Supported(self.absent_nodes)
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
            cache.resolve_and_locate_edge(
                scoping,
                SemanticEdgeQuery {
                    root: self.root(),
                    source_len: self.source_len,
                    edge,
                    track_ancestors: Flag::Lowered,
                },
                native,
                &mut ignored,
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
            cache.resolve_and_locate_edge(
                scoping,
                SemanticEdgeQuery {
                    root: self.root(),
                    source_len: self.source_len,
                    edge,
                    track_ancestors: Flag::Raised,
                },
                native,
                ancestors,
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

    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>) {
        out.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        let mask = *self.semantic_summary.get_or_init(|| {
            self.with_scoping(|scoping_ref| match scoping_ref {
                ScopingRef::Present(scoping) => semantics::compute_semantic_summary(scoping),
                ScopingRef::Absent => SemanticSummaryMask::HAS_UNREACHABLE_FLOW
                    .with(SemanticSummaryMask::HAS_IMPLICIT_RETURN),
            })
        });
        FileSemanticSummary::Supported(mask)
    }

    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        out.clear();
        self.with_scoping(|scoping_ref| {
            let ScopingRef::Present(scoping) = scoping_ref else {
                return;
            };
            let mut counts = self.access_counts.borrow_mut();
            let mut locate_cache = self.locate_cache.borrow_mut();
            semantics::collect_binding_nodes(
                scoping,
                self.root(),
                self.source_len,
                &mut counts,
                &mut locate_cache,
                filter,
                out,
            );
        });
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
