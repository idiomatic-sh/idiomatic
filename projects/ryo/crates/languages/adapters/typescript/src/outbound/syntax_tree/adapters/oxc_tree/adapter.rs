//! Zero-shadow-tree Oxc adapter lending native arena nodes through `SyntaxTreeServicePort`.

use super::constants::{ALLOCATOR_RETAIN_BYTES, ESCAPE_MARKER};
use super::passes::{children, expressions, flow, patterns, semantics, tokens};
use super::schemas;
use super::types::{
    AccessCounts, CachedPattern, LazySemantic, NativeLookup, NodeKey, OxcExpressionEffect,
    OxcFactMiss, OxcKind, OxcNode, OxcTreeInput, OxcTreeStorage,
};
use crate::domain::syntax::types::{self as syntax_types, Dialect, Kind};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use oxc_allocator::{Address, Allocator, GetAddress as _};
use oxc_ast::AstKind;
use oxc_cfg::InstructionKind;
use oxc_parser::{Parser, ParserReturn};
use oxc_semantic::{NodeId, SemanticBuilder, Stats, SymbolId};
use oxc_span::GetSpan as _;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitor, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, FlowDemand, KindMask, NodeFacts, NodeOperator, SiblingEdges,
    SyntaxToken, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    Flag, Instruments, NameText, Offset, PointName, SyntaxAcceptance, SyntaxProperty, TokenDemand,
};
use std::cell::RefCell;
use std::collections::HashMap;

/// Integer catalog value.
type Magnitude = i64;
/// Borrowed source text slice.
type SourceText = str;

/// Disjoint measurement points owned by the Oxc tree adapter.
enum OxcTreePoint {
    /// Per-worker storage allocation.
    Storage,
    /// File path dialect resolution.
    Dialect,
    /// Source parsing into the reusable Oxc arena.
    Parse,
    /// Lazy raw comment table projection when queried.
    Comments,
    /// Lazy symbol/scope analysis when queried by surviving candidates.
    Semantic,
    /// Lazy control-flow graph construction when queried by surviving candidates.
    Cfg,
    /// Lazy `FileFlow` graph projection when queried.
    Flow,
}

impl From<OxcTreePoint> for PointName {
    fn from(point: OxcTreePoint) -> Self {
        match point {
            OxcTreePoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            OxcTreePoint::Dialect => {
                concat!(module_path!(), stringify!(.), stringify!(dialect)).into()
            }
            OxcTreePoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            OxcTreePoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            OxcTreePoint::Semantic => {
                concat!(module_path!(), stringify!(.), stringify!(semantic)).into()
            }
            OxcTreePoint::Cfg => concat!(module_path!(), stringify!(.), stringify!(cfg)).into(),
            OxcTreePoint::Flow => concat!(module_path!(), stringify!(.), stringify!(flow)).into(),
        }
    }
}

/// Local tree-reader selection wired by the adapter factory.
pub(super) trait TreeSession<I, D> {
    /// Borrowed read-only syntax tree implementation for one parsed file.
    type Tree<'ast, 'a>: SyntaxTreeServicePort + From<OxcTreeInput<'ast, 'a, I, D>>
    where
        'ast: 'a,
        I: 'a,
        D: 'a;
}

/// Zero-shadow-tree Oxc syntax-tree outbound adapter.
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

/// Reset the Oxc arena after every file and drop oversized chunks above `ALLOCATOR_RETAIN_BYTES`.
fn reset_arena(arena: &mut Allocator) {
    arena.reset();
    if arena.capacity() > ALLOCATOR_RETAIN_BYTES {
        *arena = Allocator::default();
    }
}

impl<I, D, C> SyntaxTreeSessionServicePort for OxcTreeSessionService<'_, I, D, C>
where
    I: Instruments,
    D: DecodedServicePort + Send + Sync + 'static,
    C: TreeConsumerServicePort,
    Self: TreeSession<I, D>,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        demand: TokenDemand,
        flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let arena = &mut self.storage.allocator;
        let result = (|| {
            let text = str::from_utf8(source.into()).map_err(|_error| WalkError::Rejected)?;
            let dialect = self.adapter.dialect(file)?;
            let source_type = schemas::source_type_of(dialect)?;
            let source_len =
                Offset::from(u32::try_from(text.len()).map_err(|_error| WalkError::Library)?);
            let parsed = self
                .adapter
                .instruments
                .measure(OxcTreePoint::Parse.into(), || {
                    Parser::new(&*arena, text, source_type)
                        .with_options(schemas::parse_options())
                        .parse()
                });
            if parsed.panicked || !parsed.diagnostics.is_empty() {
                for issue in &parsed.diagnostics {
                    if let Some(label) = issue.labels.as_slice().first() {
                        let start = label.offset();
                        let end = label.offset().saturating_add(label.len());
                        self.consumer.syntax_diagnostic(ryo_language::ByteSpan {
                            start: Offset::from(start),
                            end: Offset::from(end),
                        });
                    }
                }
                return Err(WalkError::Rejected);
            }
            let tree = <Self as TreeSession<I, D>>::Tree::from(OxcTreeInput {
                parsed: &parsed,
                arena: &*arena,
                source: text,
                source_len,
                demand,
                flow_demand: flow,
                instruments: &self.adapter.instruments,
                decoder: &self.adapter.decoder,
            });
            C::Walk::from((&mut *self.consumer, &tree)).run()?;
            Ok(SyntaxAcceptance::Accepted)
        })();
        reset_arena(arena);
        result
    }
}

impl<'ast> LazySemantic<'ast> {
    /// Resolve `NodeId` for any native `AstKind` in O(1) directly from Oxc's node slot.
    ///
    /// Validates the indexed semantic node's `(AstType, Address)` so both `Program`
    /// (`NodeId::ROOT == NodeId::DUMMY == 0`) succeeds and unvisited nodes fail cleanly.
    fn node_id(&self, kind: AstKind<'ast>) -> Result<NodeId, OxcFactMiss> {
        let id = kind.node_id();
        let nodes = self.semantic.nodes();
        if id.index() >= nodes.len() {
            return Err(OxcFactMiss::Dynamic);
        }
        let stored = nodes.get_node(id).kind();
        if stored.ty() == kind.ty() && stored.address() == kind.address() {
            Ok(id)
        } else {
            Err(OxcFactMiss::Dynamic)
        }
    }
}

/// Borrowed read-only `SyntaxTreeServicePort` over one live Oxc `ParserReturn`.
pub(super) struct OxcTreeReader<'ast, 'a, I, D> {
    /// Parsed Oxc program and optional tokens.
    parsed: &'ast ParserReturn<'ast>,
    /// Live Oxc arena (used for regex ASTs when queried).
    arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    source: &'ast SourceText,
    /// Source byte length.
    source_len: Offset,
    /// Caller's lexical token demand.
    demand: TokenDemand,
    /// Caller's control-flow demand (determines whether the single lazy semantic build includes CFG).
    flow_demand: FlowDemand,
    /// Disjoint recorder.
    instruments: &'a I,
    /// Numeric literal exactness decoder.
    decoder: &'a D,
    /// Lazy raw comment table (`OnceCell`).
    comments: OnceCell<Vec<RawComment>>,
    /// Lazy bitset of lexical token kinds present in `parsed.tokens` + comments (`OnceCell`).
    token_kinds: OnceCell<KindMask>,
    /// Single lazy semantic model (built at most once with CFG iff `flow_demand == Active`).
    semantic: OnceCell<LazySemantic<'ast>>,
    /// Lazily built ES import target table keyed by Oxc `SymbolId` for `SyntaxProperty::QualifiedName`.
    imports: OnceCell<HashMap<SymbolId, Box<str>>>,
    /// Lazy projected `FileFlow` (`OnceCell`).
    flow: OnceCell<Result<FileFlow, WalkError>>,
    /// Per-node parsed regular-expression cache keyed by `(AstType, Address)`.
    regex_cache: RefCell<HashMap<NodeKey, CachedPattern>>,
    /// Memoized `ExpressionPure` verdicts keyed by arena address.
    pure_cache: RefCell<HashMap<Address, OxcExpressionEffect>>,
    /// Reusable scratch buffers for `push_node_tokens` (zero per-call child-span heap allocs).
    token_scratch: RefCell<tokens::TokenScratch<'ast>>,
}

impl<'ast, 'a, I, D> From<OxcTreeInput<'ast, 'a, I, D>> for OxcTreeReader<'ast, 'a, I, D> {
    fn from(input: OxcTreeInput<'ast, 'a, I, D>) -> Self {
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
            flow: OnceCell::new(),
            regex_cache: RefCell::new(HashMap::new()),
            pure_cache: RefCell::new(HashMap::new()),
            token_scratch: RefCell::new(tokens::TokenScratch::default()),
        }
    }
}

impl<'ast, I, D> SyntaxTreeServicePort for OxcTreeReader<'ast, '_, I, D>
where
    I: Instruments,
    D: DecodedServicePort,
{
    type Node = OxcNode<'ast>;

    fn root(&self) -> Self::Node {
        schemas::root_node(&self.parsed.program, self.source_len)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: syntax_types::kind_bits(Kind::Node(node.node)),
            field: node.field,
            tag: if node.tag_raw == u16::MAX {
                ryo_language::walk::concepts::syntax_tree::schema::OperatorTag::Absent
            } else {
                ryo_language::walk::concepts::syntax_tree::schema::OperatorTag::Kind(
                    ryo_language::KindBits(node.tag_raw),
                )
            },
            span: node.span,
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
        schemas::node_operator(node.kind, self.source)
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        children::push_children(node, self.source_len, out);
    }

    fn field_children(
        &self,
        node: Self::Node,
        field: ryo_language::FieldCode,
        out: &mut Vec<Self::Node>,
    ) {
        children::push_field_children(node, field, self.source_len, out);
    }

    fn field_child(
        &self,
        node: Self::Node,
        field: ryo_language::FieldCode,
    ) -> FieldChild<Self::Node> {
        children::single_field_child(node, field, self.source_len)
    }

    fn walk_preorder<V: PreorderVisitor<Self::Node>>(
        &self,
        visitor: &mut V,
    ) -> Result<(), WalkError> {
        children::walk_preorder(self.root(), self.source_len, visitor)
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

    fn semantic_diagnostics(&self, out: &mut Vec<ryo_language::ByteSpan>) {
        let analysis = SemanticBuilder::new()
            .with_check_syntax_error(true)
            .with_build_nodes(false)
            .with_cfg(false)
            .build(&self.parsed.program);
        for issue in &analysis.diagnostics {
            if let Some(label) = issue.labels.as_slice().first() {
                let start = label.offset();
                let end = label.offset().saturating_add(label.len());
                out.push(ryo_language::ByteSpan {
                    start: Offset::from(start),
                    end: Offset::from(end),
                });
            }
        }
    }

    fn has_token_kind(&self, kind: ryo_language::KindBits) -> Flag {
        if self.demand == TokenDemand::NodesOnly {
            return Flag::Lowered;
        }
        let mask = self.token_kinds.get_or_init(|| {
            use crate::domain::extras::types::Extra;
            use crate::domain::tokens::types::Token;
            let mut set = KindMask::empty();
            set.insert(syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)));
            set.insert(syntax_types::kind_bits(Kind::Extra(Extra::Error)));
            if self.parsed.program.hashbang.is_some() {
                set.insert(syntax_types::kind_bits(Kind::Extra(Extra::Hashbang)));
            }
            for comment in &self.parsed.program.comments {
                set.insert(syntax_types::kind_bits(Kind::Token(if comment.is_line() {
                    Token::Line
                } else {
                    Token::Block
                })));
            }
            let bytes = self.source.as_bytes();
            for base in [
                Kind::Token(Token::Identifier),
                Kind::Token(Token::Keyword),
                Kind::Token(Token::Punctuator),
                Kind::Token(Token::Boolean),
                Kind::Token(Token::Null),
                Kind::Token(Token::JsxText),
            ] {
                schemas::mark_possible_lexical_kinds(&mut set, base);
            }
            if bytes.contains(&b'`') {
                schemas::mark_possible_lexical_kinds(&mut set, Kind::Token(Token::Template));
            }
            if bytes.iter().any(|&b| b == b'"' || b == b'\'') {
                schemas::mark_possible_lexical_kinds(&mut set, Kind::Token(Token::String));
            }
            if bytes.contains(&b'/') {
                schemas::mark_possible_lexical_kinds(
                    &mut set,
                    Kind::Token(Token::RegularExpression),
                );
            }
            if bytes.contains(&b'#') {
                schemas::mark_possible_lexical_kinds(
                    &mut set,
                    Kind::Token(Token::PrivateIdentifier),
                );
            }
            if bytes.iter().any(u8::is_ascii_digit) {
                schemas::mark_possible_lexical_kinds(&mut set, Kind::Token(Token::Numeric));
            }
            set
        });
        mask.contains(kind)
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
                        .map(|comment| schemas::raw_comment(comment, self.source))
                        .collect()
                })
            })
            .as_slice()
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_graph(&self) -> Result<&FileFlow, WalkError> {
        if self.flow_demand == FlowDemand::Dormant {
            return Err(WalkError::Library);
        }
        let cached = self.flow.get_or_init(|| {
            let sem = self.ensure_semantic();
            self.instruments.measure(OxcTreePoint::Flow.into(), || {
                flow::build_file_flow(&sem.semantic)
            })
        });
        cached.as_ref().map_err(|err| *err)
    }
}

impl<'ast, I, D> OxcTreeReader<'ast, '_, I, D>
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
                let bytes = u32::try_from(self.source.len()).unwrap_or(u32::MAX);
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
        match property {
            SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::RangeStart
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::NumericFractionLength
            | SyntaxProperty::NumericIntegerLength
            | SyntaxProperty::NumericFractionGroup
            | SyntaxProperty::NumericIntegerGroup
            | SyntaxProperty::StringRaw
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem => Err(WalkError::Unsupported),
            SyntaxProperty::ExpressionKey
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericWidth
            | SyntaxProperty::NumericExact
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::FlowPath
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::ScopeId
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingTarget => {
                let NativeLookup::Native(native) = native_kind(node.kind) else {
                    if let OxcKind::SyntheticIdentifier(span) = node.kind
                        && property == SyntaxProperty::StaticName
                    {
                        return Ok(SyntaxValue::Text(span.source_text(self.source).into()));
                    }
                    return Ok(SyntaxValue::Absent);
                };
                self.native_fact(native, property)
            }
        }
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
        if matches!(
            property,
            SyntaxProperty::StaticName
                | SyntaxProperty::NumericRadix
                | SyntaxProperty::NumericValue
                | SyntaxProperty::NumericWidth
                | SyntaxProperty::NumericExact
        ) {
            return Ok(expressions::literal_or_name_fact(
                self.decoder,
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
            return self.flow_fact(native, property);
        }
        Ok(self.binding_or_scope_fact(native, property))
    }

    /// Answer `ExpressionKey` or memoized `ExpressionPure` directly on the live AST.
    fn expression_fact(&self, kind: AstKind<'ast>, property: SyntaxProperty) -> SyntaxValue {
        if property == SyntaxProperty::ExpressionPure {
            let addr = kind.address();
            if let Some(&cached) = self.pure_cache.borrow().get(&addr) {
                return num(Magnitude::from(cached == OxcExpressionEffect::Pure));
            }
            let effect = expressions::expression_effect(kind);
            let _prev = self.pure_cache.borrow_mut().insert(addr, effect);
            return num(Magnitude::from(effect == OxcExpressionEffect::Pure));
        }
        expressions::expression_key(kind, self.source)
    }

    /// Answer `StringDecoded`/`StringEscaped` directly or across immutable `const` alias chains.
    fn string_fact(&self, kind: AstKind<'ast>, property: SyntaxProperty) -> SyntaxValue {
        if let Ok(decoded) = semantics::decoded_string(kind) {
            return if property == SyntaxProperty::StringDecoded {
                SyntaxValue::Text(decoded.into())
            } else {
                num(Magnitude::from(
                    kind.span().source_text(self.source).contains(ESCAPE_MARKER),
                ))
            };
        }
        if !matches!(kind, AstKind::IdentifierReference(_)) {
            return SyntaxValue::Absent;
        }
        let sem = self.ensure_semantic();
        let Ok(resolved) = semantics::resolve_target(&sem.semantic, kind) else {
            return SyntaxValue::Absent;
        };
        let Ok(decoded) = semantics::decoded_string(resolved.target) else {
            return SyntaxValue::Absent;
        };
        if property == SyntaxProperty::StringDecoded {
            SyntaxValue::Text(decoded.into())
        } else {
            num(Magnitude::from(
                resolved
                    .target
                    .span()
                    .source_text(self.source)
                    .contains(ESCAPE_MARKER),
            ))
        }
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

    /// Answer `FlowPath`, `FlowReachable`, or `FlowImplicitReturn` via the single lazy semantic model.
    fn flow_fact(
        &self,
        kind: AstKind<'ast>,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if self.flow_demand == FlowDemand::Dormant {
            return Err(WalkError::Library);
        }
        let sem = self.ensure_semantic();
        let Ok(node_id) = sem.node_id(kind) else {
            return Ok(SyntaxValue::Absent);
        };
        let block = sem.semantic.nodes().cfg_id(node_id);
        if property == SyntaxProperty::FlowPath {
            return Ok(u32::try_from(block.index())
                .map_or(SyntaxValue::Absent, |idx| num(Magnitude::from(idx))));
        }
        if property == SyntaxProperty::FlowReachable {
            let live = sem
                .live
                .get_or_init(|| flow::reachable_blocks(&sem.semantic))
                .as_ref()
                .map_err(|err| *err)?;
            return Ok(live
                .get(block.index())
                .map_or(SyntaxValue::Absent, |&flag| {
                    num(Magnitude::from(flag == Flag::Raised))
                }));
        }
        let cfg = sem.semantic.cfg().ok_or(WalkError::Library)?;
        let implicit = cfg
            .basic_block(block)
            .instructions()
            .iter()
            .any(|inst| matches!(inst.kind, InstructionKind::ImplicitReturn));
        Ok(num(Magnitude::from(implicit)))
    }

    /// Answer `Binding*` and `ScopeId` directly from Oxc's lazy semantic tables.
    fn binding_or_scope_fact(&self, kind: AstKind<'ast>, property: SyntaxProperty) -> SyntaxValue {
        let sem = self.ensure_semantic();
        if property == SyntaxProperty::ScopeId {
            return sem.node_id(kind).map_or(SyntaxValue::Absent, |id| {
                num(Magnitude::from(
                    sem.semantic.nodes().get_node(id).scope_id().raw().get(),
                ))
            });
        }
        if matches!(
            property,
            SyntaxProperty::BindingDepth | SyntaxProperty::BindingTarget
        ) {
            let Ok(resolved) = semantics::resolve_target(&sem.semantic, kind) else {
                return SyntaxValue::Absent;
            };
            if property == SyntaxProperty::BindingDepth {
                return if matches!(kind, AstKind::IdentifierReference(_)) {
                    num(resolved.depth)
                } else {
                    SyntaxValue::Absent
                };
            }
            return semantics::target_value(resolved).unwrap_or(SyntaxValue::Absent);
        }
        let mut counts = sem.counts.borrow_mut();
        semantics::binding_fact(&sem.semantic, kind, property, &mut counts)
            .unwrap_or(SyntaxValue::Absent)
    }
}

/// Extract the underlying native `AstKind` for fact evaluation.
fn native_kind(kind: OxcKind<'_>) -> NativeLookup<'_> {
    match kind {
        OxcKind::Native(native) => NativeLookup::Native(native),
        OxcKind::AnnotatedParam(param) | OxcKind::AnnotatedParamBare(param) => {
            NativeLookup::Native(children::binding_kind(&param.pattern))
        }
        OxcKind::AnnotatedRest(rest) => {
            NativeLookup::Native(AstKind::BindingRestElement(&rest.rest))
        }
        OxcKind::AnnotatedCatch(param) => {
            NativeLookup::Native(children::binding_kind(&param.pattern))
        }
        OxcKind::AnnotatedVarDecl(decl) => {
            NativeLookup::Native(children::binding_kind(&decl.id))
        }
        OxcKind::ParameterProperty(_)
        | OxcKind::ParameterDefault(_)
        | OxcKind::AssignTargetDefault(_)
        | OxcKind::SyntheticIdentifier(_) => NativeLookup::Synthetic,
    }
}

/// Construct a numeric `SyntaxValue`.
#[inline]
fn num(value: Magnitude) -> SyntaxValue {
    SyntaxValue::Number(value.into())
}
