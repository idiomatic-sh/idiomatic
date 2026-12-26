//! Zero-shadow-tree Oxc adapter lending native arena nodes through `SyntaxTreeServicePort`.

use super::passes::{
    children, expressions, facts, flow, patterns, semantics, single_child, tokens,
};
use super::schemas;
use super::types::{
    AccessCounts, CachedPattern, EarlySyntaxStatus, ImportTarget, InterestTable, LazySemantic,
    NativeLookup, NodeIdx, NodeKey, NumericExactSpec, OxcExpressionEffect, OxcKind, OxcNode,
    OxcTreeInput, OxcTreePoint, OxcTreeStorage, SourceText, TokenScratch, WalkFrame,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Dialect, Kind, WrittenDigits};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use oxc_allocator::{Address, Allocator, GetAddress as _};
use oxc_ast::AstKind;
use oxc_parser::{Parser, ParserReturn};
use oxc_semantic::{SemanticBuilder, Stats, SymbolId};
use oxc_span::GetSpan as _;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, FlowDemand, KindMask, NodeFacts, NodeInterest, NodeLookup,
    NodeOperator, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty, TokenDemand,
};
use std::cell::RefCell;
use std::collections::HashMap;
use strum::{EnumCount as _, IntoEnumIterator as _};

/// Internal view-binding contract mapping `OxcTreeSessionService` to its borrowed tree view.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;

    /// Bind one parsed Oxc program into the session's associated `SyntaxTreeServicePort`.
    fn view<'ast>(
        &self,
        parsed: &'ast ParserReturn<'ast>,
        arena: &'ast Allocator,
        source: SourceText<'ast>,
        source_len: Offset,
        demand: TokenDemand,
        flow_demand: FlowDemand,
    ) -> Self::View<'ast>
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
            .measure(OxcTreePoint::Storage.into(), OxcTreeStorage::default)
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

    fn view<'ast>(
        &self,
        parsed: &'ast ParserReturn<'ast>,
        arena: &'ast Allocator,
        source: SourceText<'ast>,
        source_len: Offset,
        demand: TokenDemand,
        flow_demand: FlowDemand,
    ) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(OxcTreeInput {
            parsed,
            arena,
            source,
            source_len,
            demand,
            flow_demand,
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
        demand: TokenDemand,
        flow: FlowDemand,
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
            let (parsed, early_status, early_spans) = self
                .adapter
                .instruments
                .measure(OxcTreePoint::Parse.into(), || {
                    let parsed = Parser::new(&self.storage.allocator, text, source_type)
                        .with_options(schemas::parse_options())
                        .parse();
                    if parsed.panicked || !parsed.diagnostics.is_empty() {
                        return (parsed, EarlySyntaxStatus::Accepted, Vec::new());
                    }
                    let mut spans = Vec::new();
                    let status = facts::collect_semantic_diagnostics(&parsed.program, &mut spans);
                    (parsed, status, spans)
                });
            if parsed.panicked || !parsed.diagnostics.is_empty() {
                let mut spans = Vec::with_capacity(parsed.diagnostics.len());
                facts::collect_parse_diagnostics(&parsed, &mut spans);
                for span in spans {
                    self.consumer.syntax_diagnostic(span);
                }
                return Err(WalkError::Rejected);
            }
            if early_status == EarlySyntaxStatus::Rejected {
                for span in early_spans {
                    self.consumer.syntax_diagnostic(span);
                }
                return Err(WalkError::Rejected);
            }
            let tree = self.view(
                &parsed,
                &self.storage.allocator,
                SourceText(text),
                source_len,
                demand,
                flow,
            );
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
    /// Live Oxc arena (used for regex ASTs when queried).
    arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length.
    source_len: Offset,
    /// Caller's lexical token demand.
    demand: TokenDemand,
    /// Caller's control-flow demand (determines whether the single lazy semantic build includes CFG).
    flow_demand: FlowDemand,
    /// Disjoint recorder.
    instruments: &'ast I,
    /// Numeric literal exactness decoder.
    decoder: &'ast D,
    /// Lazy raw comment table (`OnceCell`).
    comments: OnceCell<Vec<RawComment>>,
    /// Lazy bitset of lexical token kinds present in `parsed.tokens` + comments (`OnceCell`).
    token_kinds: OnceCell<KindMask>,
    /// Single lazy semantic model (built at most once with CFG iff `flow_demand == Active`).
    semantic: OnceCell<LazySemantic<'ast>>,
    /// Lazily built ES import target table keyed by Oxc `SymbolId` for `SyntaxProperty::QualifiedName`.
    imports: OnceCell<HashMap<SymbolId, ImportTarget>>,
    /// Per-region lazy projected `FlowRegion` cache keyed by entry `NodeIdx`.
    flow_regions: RefCell<HashMap<NodeIdx, FlowRegion>>,
    /// Per-node parsed regular-expression cache keyed by `(AstType, Address)`.
    regex_cache: RefCell<HashMap<NodeKey, CachedPattern>>,
    /// Memoized `ExpressionPure` verdicts keyed by arena address.
    pure_cache: RefCell<HashMap<Address, OxcExpressionEffect>>,
    /// Reusable scratch buffers for `push_node_tokens`.
    token_scratch: RefCell<TokenScratch<'ast>>,
}

impl<'ast, I, D> From<OxcTreeInput<'ast, I, D>> for OxcTreeReader<'ast, I, D> {
    fn from(input: OxcTreeInput<'ast, I, D>) -> Self {
        Self {
            parsed: input.parsed,
            arena: input.arena,
            source: input.source,
            source_len: input.source_len,
            demand: input.demand,
            flow_demand: input.flow_demand,
            instruments: input.instruments,
            decoder: input.decoder,
            comments: OnceCell::new(),
            token_kinds: OnceCell::new(),
            semantic: OnceCell::new(),
            imports: OnceCell::new(),
            flow_regions: RefCell::new(HashMap::new()),
            regex_cache: RefCell::new(HashMap::new()),
            pure_cache: RefCell::new(HashMap::new()),
            token_scratch: RefCell::new(TokenScratch::default()),
        }
    }
}

/// Bound preorder traversal session pairing an `OxcTreeReader` with one engine visitor.
pub(crate) struct OxcPreorderWalkService<'a, T, V> {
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
        let mut interests = [NodeInterest::Visit; Node::COUNT];
        for node_kind in Node::iter() {
            let bits = syntax_types::kind_bits(Kind::Node(node_kind));
            if let Some(slot) = interests.get_mut(usize::from(u16::from(bits))) {
                *slot = self.visitor.interest(bits);
            }
        }
        let table = InterestTable(interests);
        let mut stack = Vec::with_capacity(128);
        let mut kids = Vec::with_capacity(32);
        stack.push(WalkFrame::Enter(self.tree.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                WalkFrame::Leave(node) => self.visitor.leave(node),
                WalkFrame::Enter(node) => {
                    let bits = syntax_types::kind_bits(Kind::Node(node.node));
                    let interest = table
                        .0
                        .get(usize::from(u16::from(bits)))
                        .copied()
                        .unwrap_or(NodeInterest::Visit);
                    match interest {
                        NodeInterest::SkipSubtree => {}
                        NodeInterest::DescendOnly => {
                            if node.leaf == Flag::Lowered {
                                kids.clear();
                                children::push_children_with_interest(
                                    node,
                                    self.tree.source_len,
                                    &table,
                                    &mut kids,
                                );
                                for &child in kids.iter().rev() {
                                    stack.push(WalkFrame::Enter(child));
                                }
                            }
                        }
                        NodeInterest::AncestorsOnly => {
                            if node.leaf == Flag::Lowered
                                && self.visitor.enter(node, facts::node_facts_of(node))?
                                    == WalkDecision::Descend
                            {
                                stack.push(WalkFrame::Leave(node));
                                kids.clear();
                                children::push_children_with_interest(
                                    node,
                                    self.tree.source_len,
                                    &table,
                                    &mut kids,
                                );
                                for &child in kids.iter().rev() {
                                    stack.push(WalkFrame::Enter(child));
                                }
                            }
                        }
                        NodeInterest::Visit => {
                            let node_facts = facts::node_facts_of(node);
                            if node.leaf == Flag::Raised {
                                self.visitor.visit_leaf(node, node_facts)?;
                            } else if self.visitor.enter(node, node_facts)? == WalkDecision::Descend
                            {
                                stack.push(WalkFrame::Leave(node));
                                kids.clear();
                                children::push_children_with_interest(
                                    node,
                                    self.tree.source_len,
                                    &table,
                                    &mut kids,
                                );
                                for &child in kids.iter().rev() {
                                    stack.push(WalkFrame::Enter(child));
                                }
                            } else {
                                // Visitor declined to descend into this subtree.
                            }
                        }
                    }
                }
            }
        }
        Ok(())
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

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        children::push_children(node, self.source_len, out);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        children::push_field_children(node, field, self.source_len, out);
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        single_child::single_field_child(node, field, self.source_len)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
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

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.query_fact(node, property)
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if owner.span == token.span {
            return self.query_fact(owner, property);
        }
        Ok(SyntaxValue::Absent)
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.demand == TokenDemand::NodesOnly {
            return Flag::Lowered;
        }
        let mask = self
            .token_kinds
            .get_or_init(|| facts::build_token_kind_mask(self.parsed, self.source));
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

    fn semantic_edge(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        track_ancestors: Flag,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            return NodeLookup::Absent;
        };
        let Ok(target) =
            semantics::resolve_semantic_target(&self.ensure_semantic().semantic, native, edge)
        else {
            return NodeLookup::Absent;
        };
        semantics::locate_semantic_node(
            self.root(),
            self.source_len,
            target,
            track_ancestors,
            ancestors,
        )
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        if self.flow_demand == FlowDemand::Dormant {
            return Err(WalkError::Library);
        }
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

impl<'ast, I, D> OxcTreeReader<'ast, I, D>
where
    I: Instruments,
    D: DecodedServicePort,
{
    /// Build or borrow the single lazy semantic model (with CFG iff `flow_demand == Active`).
    fn ensure_semantic(&self) -> &LazySemantic<'ast> {
        self.semantic.get_or_init(|| {
            let with_cfg = self.flow_demand == FlowDemand::Active;
            let point = if with_cfg {
                OxcTreePoint::Cfg.into()
            } else {
                OxcTreePoint::Semantic.into()
            };
            let analysis = self.instruments.measure(point, || {
                let bytes = u32::try_from(self.source.0.len()).unwrap_or(u32::MAX);
                let stats = Stats::new(
                    (bytes / 12).max(16),
                    (bytes / 120).max(4),
                    (bytes / 48).max(8),
                    (bytes / 24).max(8),
                );
                SemanticBuilder::new()
                    .with_build_nodes(true)
                    .with_cfg(with_cfg)
                    .with_stats(stats)
                    .build(&self.parsed.program)
            });
            LazySemantic {
                semantic: analysis.semantic,
                live: OnceCell::new(),
                counts: RefCell::new(AccessCounts::default()),
            }
        })
    }

    /// Dispatch one `SyntaxProperty` query on a live `OxcNode` with strict fail-loud refusal on unsupported properties.
    fn query_fact(
        &self,
        node: OxcNode<'ast>,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::property_supported(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            if let OxcKind::SyntheticIdentifier(span) = node.kind
                && property == SyntaxProperty::StaticName
            {
                return Ok(SyntaxValue::Text(span.source_text(self.source.0).into()));
            }
            return Ok(SyntaxValue::Absent);
        };
        self.native_fact(native, property)
    }

    /// Evaluate a supported `SyntaxProperty` against a native `AstKind`.
    fn native_fact(
        &self,
        native: AstKind<'ast>,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if matches!(
            property,
            SyntaxProperty::ExpressionKey | SyntaxProperty::ExpressionPure
        ) {
            return Ok(self.expression_fact(native, property));
        }
        if property == SyntaxProperty::QualifiedName {
            let sem = self.ensure_semantic();
            let imports = self
                .imports
                .get_or_init(|| expressions::collect_imports(&self.parsed.program));
            return Ok(expressions::qualified_name_fact(
                native,
                sem.semantic.scoping(),
                imports,
            ));
        }
        if property == SyntaxProperty::NumericExact {
            return Ok(match facts::numeric_exact_spec(self.source, native) {
                NumericExactSpec::Absent => SyntaxValue::Absent,
                NumericExactSpec::Exact => SyntaxValue::Number(1_i64.into()),
                NumericExactSpec::Check(raw, bits) => {
                    let digits = WrittenDigits::from(NameText::from(raw.0));
                    let exact = Option::<NameText<'_>>::from(&digits).is_some_and(|text| {
                        self.decoder.exact_digits(text, bits) == Flag::Raised
                    });
                    SyntaxValue::Number(i64::from(exact).into())
                }
            });
        }
        if matches!(
            property,
            SyntaxProperty::StaticName
                | SyntaxProperty::NumericRadix
                | SyntaxProperty::NumericValue
        ) {
            return Ok(expressions::literal_or_name_fact(
                self.source,
                native,
                property,
            ));
        }
        if matches!(
            property,
            SyntaxProperty::StringDecoded | SyntaxProperty::StringEscaped
        ) {
            return Ok(self.string_fact(native, property));
        }
        if matches!(
            property,
            SyntaxProperty::PatternStatus
                | SyntaxProperty::PatternFlags
                | SyntaxProperty::PatternCharacter
                | SyntaxProperty::PatternClass
                | SyntaxProperty::PatternReference
                | SyntaxProperty::PatternIssue
                | SyntaxProperty::PatternSequence
        ) {
            return Ok(self.pattern_fact(native, property));
        }
        if matches!(
            property,
            SyntaxProperty::FlowPath
                | SyntaxProperty::FlowReachable
                | SyntaxProperty::FlowImplicitReturn
        ) {
            if self.flow_demand == FlowDemand::Dormant {
                return Err(WalkError::Library);
            }
            return facts::flow_fact(self.ensure_semantic(), native, property);
        }
        if matches!(
            property,
            SyntaxProperty::BindingDepth | SyntaxProperty::BindingTarget
        ) && !matches!(native, AstKind::IdentifierReference(_))
        {
            return Ok(SyntaxValue::Absent);
        }
        if property != SyntaxProperty::ScopeId
            && !matches!(
                native,
                AstKind::IdentifierReference(_) | AstKind::BindingIdentifier(_)
            )
        {
            return Ok(SyntaxValue::Absent);
        }
        Ok(facts::binding_or_scope_fact(
            self.ensure_semantic(),
            native,
            property,
        ))
    }

    /// Answer `ExpressionKey` or memoized `ExpressionPure` directly on the live AST.
    fn expression_fact(&self, kind: AstKind<'ast>, property: SyntaxProperty) -> SyntaxValue {
        if property == SyntaxProperty::ExpressionPure {
            if let Ok(effect) = facts::fast_expression_effect(kind) {
                return SyntaxValue::Number(i64::from(effect == OxcExpressionEffect::Pure).into());
            }
            let addr = kind.address();
            let mut cache = self.pure_cache.borrow_mut();
            let effect = *cache
                .entry(addr)
                .or_insert_with(|| expressions::expression_effect(kind, self.source_len));
            return SyntaxValue::Number(i64::from(effect == OxcExpressionEffect::Pure).into());
        }
        expressions::expression_key(kind, self.source, self.source_len)
    }

    /// Answer `StringDecoded`/`StringEscaped` directly or across immutable `const` alias chains.
    fn string_fact(&self, kind: AstKind<'ast>, property: SyntaxProperty) -> SyntaxValue {
        if let Ok(direct) = facts::direct_string_fact(self.source, kind, property) {
            return direct;
        }
        if !matches!(kind, AstKind::IdentifierReference(_)) {
            return SyntaxValue::Absent;
        }
        facts::resolved_string_fact(self.source, self.ensure_semantic(), kind, property)
    }

    /// Answer `Pattern*` properties with carrier validation before `NodeKey`-keyed cache lookup.
    fn pattern_fact(&self, kind: AstKind<'ast>, property: SyntaxProperty) -> SyntaxValue {
        if !matches!(
            kind,
            AstKind::RegExpLiteral(_)
                | AstKind::CallExpression(_)
                | AstKind::NewExpression(_)
                | AstKind::IdentifierReference(_)
        ) {
            return SyntaxValue::Absent;
        }
        let cache_key = NodeKey {
            ty: kind.ty(),
            addr: kind.address(),
        };
        if let Some(cached) = self.regex_cache.borrow().get(&cache_key) {
            return patterns::project_cached_pattern(cached, property);
        }
        let input = if let AstKind::RegExpLiteral(lit) = kind {
            let Ok(parsed) = patterns::literal_pattern_input(self.source, lit.span) else {
                return SyntaxValue::Absent;
            };
            parsed
        } else {
            let sem = self.ensure_semantic();
            let Ok(resolved) = semantics::resolve_target(&sem.semantic, kind) else {
                return SyntaxValue::Absent;
            };
            let Ok(parsed) = patterns::constructor_pattern_input(&sem.semantic, resolved.target)
            else {
                return SyntaxValue::Absent;
            };
            parsed
        };
        let cached = patterns::parse_pattern(self.arena, self.source, kind.span(), &input);
        let value = patterns::project_cached_pattern(&cached, property);
        drop(self.regex_cache.borrow_mut().insert(cache_key, cached));
        value
    }
}
