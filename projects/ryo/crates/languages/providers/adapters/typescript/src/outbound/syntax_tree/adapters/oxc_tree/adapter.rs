//! Zero-shadow-tree Oxc adapter lending native arena nodes through `SyntaxTreeServicePort`.

use super::constants::PROVIDER_IDENTITY;
use super::passes::facts;
use super::passes::facts_nesting::{self, NestingCheck};
use super::passes::flow_reach_map::ReachabilityMap;
use super::passes::imports::ImportBindings;
use super::passes::query_facts::{
    self, ActiveScoping, FileFactCtx, LocalBytesOutcome, LocalFactOutcome,
};
use super::passes::scratch::{
    self as scratch_pass, LazyScoping, OxcReaderScratch, OxcTreeInput, OxcTreeStorage, OxcViewSpec,
};
use super::passes::walk::{self, OxcPreorderTraversal, OxcWalkStep};
use super::passes::{children, early_syntax, flow, flow_reach, single_child};
use super::schemas;
use super::types::{
    DeferredFacts, InterestTable, LazySemantic, NativeLookup, NumericExactSpec, OxcNode,
    OxcTreePoint, ScopingRef, SemanticEdgeQuery, SourceText,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{
    self as syntax_types, DecodedDigits, Dialect, Kind, WrittenDigits,
};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::SessionState;
use core::cell::{OnceCell, RefCell};
use oxc_allocator::Allocator;
use oxc_parser::{Parser, ParserReturn};
use ryo_language::ProviderCapabilities;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FieldChild, FileSemanticSummary, KindMask, NodeFacts,
    NodeInterest, NodeLookup, NodeOperator, ScopedDirective, SemanticEdge, SemanticSummaryMask,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use strum::{EnumCount as _, IntoEnumIterator as _};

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
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = OxcTreeSessionService<'a, I, D, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(OxcTreePoint::Storage.into(), || OxcTreeStorage {
                allocator: Allocator::new(),
                scratch: scratch_pass::new_scratch(),
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure_leaf(OxcTreePoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> ProviderIdentity {
        self.instruments
            .measure_leaf(OxcTreePoint::Identity.into(), || {
                ProviderIdentity::from(PROVIDER_IDENTITY)
            })
    }

    fn dialect(&self, file: NameText<'_>) -> Result<Dialect, WalkError> {
        self.instruments
            .measure(OxcTreePoint::Dialect.into(), || schemas::dialect_of(file))
    }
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
            arena: spec.arena,
            source: spec.source,
            source_len: spec.source_len,
            absent_nodes: spec.absent_nodes,
            instruments: &self.adapter.instruments,
            decoder: &self.adapter.decoder,
            scratch: spec.scratch,
        })
    }
}

impl<'a, I, D, C>
    From<(
        &'a SyntaxTreeOxcTreeAdapter<I, D>,
        SessionState<'a, C, OxcTreeStorage>,
    )> for OxcTreeSessionService<'a, I, D, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeOxcTreeAdapter<I, D>,
            SessionState<'a, C, OxcTreeStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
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
        let mut scratch =
            core::mem::replace(&mut self.storage.scratch, scratch_pass::new_scratch());
        let result = (|| {
            let validated = walk::validate_utf8_source(source)?;
            let source_type = schemas::source_type_of(self.adapter.dialect(file)?)?;
            if let NestingCheck::ExceededAt(span) =
                facts_nesting::check_delimiter_nesting(validated.text)
            {
                self.consumer.syntax_diagnostic(span);
                return Ok(SyntaxAcceptance::Rejected);
            }
            let parse_token = self.adapter.instruments.enter(OxcTreePoint::Parse.into());
            let parsed = Parser::new(&self.storage.allocator, validated.text.0, source_type)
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
            scratch_pass::reset_scratch(&mut scratch);
            let tree = self.view(OxcViewSpec {
                parsed: &parsed,
                arena: &self.storage.allocator,
                source: validated.text,
                source_len: validated.len,
                absent_nodes,
                scratch: &mut scratch,
            });
            C::Walk::from((&mut *self.consumer, &tree)).run()?;
            Ok(SyntaxAcceptance::Accepted)
        })();
        self.storage.scratch = scratch;
        facts::reset_arena(&mut self.storage.allocator);
        scratch_pass::reset_scratch(&mut self.storage.scratch);
        result
    }
}

/// Bound preorder traversal session pairing an `OxcTreeReader` with one engine visitor.
pub(super) struct OxcPreorderWalkService<'a, T, V> {
    /// Borrowed Oxc syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for OxcPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, D, V> PreorderWalkServicePort
    for OxcPreorderWalkService<'_, OxcTreeReader<'ast, I, D>, V>
where
    I: Instruments,
    D: DecodedServicePort,
    V: PreorderVisitorServicePort<OxcNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let mut active_interests = [NodeInterest::Visit; Node::COUNT];
        let mut structural_interests = [NodeInterest::Visit; Node::COUNT];
        for node_kind in Node::iter() {
            let bits = syntax_types::kind_bits(Kind::Node(node_kind));
            let idx = usize::from(u16::from(bits));
            if let Some(slot) = active_interests.get_mut(idx) {
                *slot = self.visitor.interest(bits);
            }
            if let Some(slot) = structural_interests.get_mut(idx) {
                *slot = self.visitor.structural_interest(bits);
            }
        }
        let active_table = InterestTable(active_interests);
        let structural_table = InterestTable(structural_interests);
        let mut traversal = OxcPreorderTraversal::new(
            self.tree.root(),
            self.tree.source_len,
            &active_table,
            &structural_table,
        );
        loop {
            match traversal.next_step() {
                OxcWalkStep::Done => break,
                OxcWalkStep::Leave(node) => self.visitor.leave(node),
                OxcWalkStep::VisitLeaf { node, facts } => self.visitor.visit_leaf(node, facts)?,
                OxcWalkStep::EnterAncestor { node, kind } => {
                    let decision = self.visitor.enter_ancestor(node, kind)?;
                    traversal.descend(node, decision);
                }
                OxcWalkStep::EnterBranch { node, facts } => {
                    let decision = self.visitor.enter(node, facts)?;
                    traversal.descend(node, decision);
                }
            }
        }
        Ok(())
    }
}

/// Borrowed read-only `SyntaxTreeServicePort` over one live Oxc `ParserReturn`.
pub(super) struct OxcTreeReader<'ast, I, D> {
    /// Parsed Oxc program and optional tokens.
    parsed: &'ast ParserReturn<'ast>,
    /// Lazily constructed `Scoping`-only semantic model, dropped before any full build.
    scoping: RefCell<LazyScoping<'ast>>,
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
    imports: OnceCell<ImportBindings<'ast>>,
    /// Lazily computed pure-AST reachability map for `SyntaxProperty::FlowReachable`.
    flow_reach: OnceCell<ReachabilityMap>,
    /// Lazily computed sound file-level semantic summary bitmask (zero `oxc_cfg` builds).
    semantic_summary: OnceCell<SemanticSummaryMask>,
    /// Consolidated per-file mutable scratch and memoization caches.
    scratch: RefCell<OxcReaderScratch<'ast>>,
}

impl<'ast, I, D> From<OxcTreeInput<'ast, I, D>> for OxcTreeReader<'ast, I, D> {
    fn from(input: OxcTreeInput<'ast, I, D>) -> Self {
        Self {
            parsed: input.parsed,
            scoping: RefCell::new(LazyScoping::Unbuilt),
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
            flow_reach: OnceCell::new(),
            semantic_summary: OnceCell::new(),
            scratch: RefCell::new(OxcReaderScratch::bind(input.scratch)),
        }
    }
}

impl<'ast, I, D> OxcTreeReader<'ast, I, D>
where
    I: Instruments,
    D: DecodedServicePort,
{
    /// Package read-only file-level context for stateless `query_facts` helpers.
    #[inline]
    fn file_ctx(&self) -> FileFactCtx<'_, 'ast> {
        FileFactCtx {
            arena: self.arena,
            source: self.source,
            source_len: self.source_len,
            root: self.root(),
            program: &self.parsed.program,
            imports: &self.imports,
        }
    }

    /// Borrow or lazily compute the lexical token presence bitset.
    #[inline]
    fn token_kind_mask(&self) -> &KindMask {
        self.token_kinds
            .get_or_init(|| facts::build_token_kind_mask(self.parsed, self.source, self.source_len))
    }

    /// Borrow or lazily compute the pure-AST reachability map for `SyntaxProperty::FlowReachable`.
    fn ensure_flow_reach(&self) -> Result<&ReachabilityMap, WalkError> {
        if let Some(cached) = self.flow_reach.get() {
            return Ok(cached);
        }
        let built = flow_reach::analyze(&self.parsed.program)?;
        if self.flow_reach.set(built).is_err() {
            return Err(WalkError::Library);
        }
        self.flow_reach.get().ok_or(WalkError::Library)
    }

    /// Borrow the active `Scoping`, lazily building a `Scoping`-only model when no full model exists.
    fn active_scoping(&self) -> ActiveScoping<'_, 'ast> {
        if let Some(full) = self.semantic.get() {
            return ActiveScoping::Full(full.semantic.scoping());
        }
        if self.parsed.program.body.is_empty() && self.parsed.program.directives.is_empty() {
            return ActiveScoping::Absent;
        }
        {
            let mut slot = self.scoping.borrow_mut();
            if matches!(*slot, LazyScoping::Unbuilt) {
                let tok = self.instruments.enter(OxcTreePoint::Semantic.into());
                let built = facts::build_scoping_semantic(&self.parsed.program, self.source_len);
                let counts = facts::scoping_semantic_counts(&built);
                self.instruments.leave(tok, &counts);
                *slot = LazyScoping::Built(Box::new(built));
            }
        }
        ActiveScoping::Lazy(self.scoping.borrow())
    }

    /// Build or borrow the single lazy full semantic + CFG model (dropping any prior `LazyScoping` first).
    fn ensure_semantic(&self) -> &LazySemantic<'ast> {
        self.semantic.get_or_init(|| {
            let prev =
                walk::take_prev_scoping_stats(&mut self.scoping.borrow_mut(), self.source_len);
            let tok = self.instruments.enter(OxcTreePoint::Cfg.into());
            let semantic = facts::build_semantic(&self.parsed.program, self.source_len, prev.stats);
            let counts = facts::full_semantic_counts();
            self.instruments.leave(tok, &counts);
            if prev.had_scoping == Flag::Raised {
                self.scratch.borrow_mut().clear_symbol_caches();
            }
            LazySemantic { semantic }
        })
    }

    /// Resolve a `SemanticEdge` using a prebuilt `SemanticEdgeQuery`.
    fn locate_edge(
        &self,
        node: OxcNode<'ast>,
        query: SemanticEdgeQuery<'ast>,
        ancestors: &mut Vec<OxcNode<'ast>>,
    ) -> NodeLookup<OxcNode<'ast>> {
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            return NodeLookup::Absent;
        };
        let active = self.active_scoping();
        let ScopingRef::Present(scoping) = active.get() else {
            return NodeLookup::Absent;
        };
        self.scratch
            .borrow_mut()
            .locate_cache
            .resolve_and_locate_edge(scoping, query, native, ancestors)
    }

    /// Dispatch one `SyntaxProperty` query on a live `OxcNode` with fail-loud refusal on unsupported properties.
    fn query_fact(
        &self,
        node: OxcNode<'ast>,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::property_supported(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let file = self.file_ctx();
        let local = {
            let mut scratch = self.scratch.borrow_mut();
            query_facts::eval_local_fact(file, node, property, &mut scratch)
        };
        match local {
            LocalFactOutcome::Resolved(val) => Ok(val),
            LocalFactOutcome::NeedsDecoder(spec) => Ok(match spec {
                NumericExactSpec::Absent => SyntaxValue::Absent,
                NumericExactSpec::Exact => SyntaxValue::Number(1_i64.into()),
                NumericExactSpec::Check(raw, bits) => {
                    let digits = WrittenDigits::from(NameText::from(raw.0));
                    let exact = match DecodedDigits::from(&digits) {
                        DecodedDigits::Text(text) => {
                            self.decoder.exact_digits(text, bits) == Flag::Raised
                        }
                        DecodedDigits::Unavailable => false,
                    };
                    SyntaxValue::Number(i64::from(exact).into())
                }
            }),
            LocalFactOutcome::NeedsFlowReach(native) => {
                let reach = self.ensure_flow_reach()?;
                Ok(SyntaxValue::Number(
                    i64::from(reach.is_reachable(native)? == Flag::Raised).into(),
                ))
            }
            LocalFactOutcome::NeedsSemantic(native) => {
                if property == SyntaxProperty::ScopeId {
                    Ok(facts::scope_id_fact(self.ensure_semantic(), native))
                } else {
                    facts::flow_fact(self.ensure_semantic(), native, property)
                }
            }
            LocalFactOutcome::NeedsScoping(native) => {
                let active = self.active_scoping();
                let mut scratch = self.scratch.borrow_mut();
                Ok(query_facts::eval_scoping_fact(
                    file,
                    active.get(),
                    native,
                    property,
                    &mut scratch,
                ))
            }
        }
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
        syntax_types::kind_bits(Kind::Node(node.node))
    }

    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        let file = self.file_ctx();
        let local = {
            let mut scratch = self.scratch.borrow_mut();
            query_facts::eval_local_fact_bytes(file, node, property, &mut scratch)
        };
        let resolved = match local {
            LocalBytesOutcome::Resolved(bytes) => bytes,
            LocalBytesOutcome::NeedsScoping(native) => {
                let active = self.active_scoping();
                let mut scratch = self.scratch.borrow_mut();
                query_facts::eval_scoping_fact_bytes(
                    file,
                    active.get(),
                    native,
                    property,
                    &mut scratch,
                )
            }
            LocalBytesOutcome::Fallback => {
                let val = self.query_fact(node, property)?;
                query_facts::value_to_fact_bytes(val, &mut self.scratch.borrow_mut())
            }
        };
        Ok(query_facts::into_syntax_fact_bytes(
            resolved,
            &mut self.scratch.borrow_mut(),
        ))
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
        self.scratch.borrow_mut().token_scratch.push_node_tokens(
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
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        if span.start >= span.end {
            return;
        }
        let mut stack = vec![node];
        let mut children = Vec::new();
        while let Some(cur) = stack.pop() {
            self.tokens(cur, selection, out);
            if self.is_leaf(cur) == Flag::Lowered {
                children.clear();
                self.children(cur, &mut children);
                stack.extend(children.iter().rev().copied());
            }
        }
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let span = ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(1_u32),
        };
        self.span_tokens(self.root(), span, selection, out);
    }

    #[inline]
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Supported(self.absent_nodes)
    }

    #[inline]
    fn token_kind_masks(&self) -> TokenKindMasks {
        let present = *self.token_kind_mask();
        TokenKindMasks::supported(present, present)
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.token_kind_mask()[kind]
    }

    fn comments(&self) -> &[RawComment] {
        if self.parsed.program.comments.is_empty() {
            return &[];
        }
        self.comments
            .get_or_init(|| {
                self.instruments.measure(OxcTreePoint::Comments.into(), || {
                    walk::collect_comments(&self.parsed.program, self.source)
                })
            })
            .as_slice()
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let mut ignored = Vec::new();
        self.locate_edge(
            node,
            query_facts::edge_query_ignore_ancestors(self.root(), self.source_len, edge),
            &mut ignored,
        )
    }

    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        self.locate_edge(
            node,
            query_facts::edge_query_with_ancestors(self.root(), self.source_len, edge),
            ancestors,
        )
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
        let mask = *self
            .semantic_summary
            .get_or_init(|| query_facts::resolve_semantic_summary(self.active_scoping().get()));
        FileSemanticSummary::Supported(mask)
    }

    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        out.clear();
        let active = self.active_scoping();
        let ScopingRef::Present(scoping) = active.get() else {
            return;
        };
        self.scratch.borrow_mut().collect_binding_nodes(
            scoping,
            self.root(),
            self.source_len,
            filter,
            out,
        );
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let sem = self.ensure_semantic();
        let owner = walk::resolve_flow_owner(sem, entry.kind)?;
        if let Some(cached) = self.scratch.borrow().flow_regions.get(&owner.key) {
            return Ok(cached.clone());
        }
        let entry_blk = sem.semantic.nodes().cfg_id(owner.id);
        let built = self.instruments.measure(OxcTreePoint::Flow.into(), || {
            flow::build_flow_region(&sem.semantic, owner.id, entry_blk)
        })?;
        drop(
            self.scratch
                .borrow_mut()
                .flow_regions
                .insert(owner.key, built.clone()),
        );
        Ok(built)
    }
}
