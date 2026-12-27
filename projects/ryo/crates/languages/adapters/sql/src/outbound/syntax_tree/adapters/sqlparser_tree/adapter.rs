//! `SyntaxTreeOutboundPort`, `SyntaxTreeServicePort`, and `PreorderWalkServicePort` over `sqlparser`.

mod walk;

pub(crate) use self::walk::SqlPreorderWalkService;
use self::walk::record_facts;
use super::constants::BOM;
use super::passes::{comments, facts, parse, scope, tokens};
use super::schemas;
use super::types::{
    DecodedLookup, LazySqlDirectTokens, LineIndex, NodeLink, ParseFailure, RecordLookup,
    ShapeBuffer, SingleFieldMatch, SqlBindings, SqlLexeme, SqlNode, SqlNodeRecord, SqlPoint,
    SqlSlice, SqlSource, SqlStorage, SqlTextBuffer, SqlTreeInput,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind, SqlFileRecognition};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use core::marker::PhantomData;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{AnchorSpan, SemanticAnchorQuery};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, KindMask,
    NodeFacts, NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxToken, TokenKindMasks, TokenSelection,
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

/// Construct an empty worker-local SQL parse arena.
pub(super) fn empty_storage() -> SqlStorage {
    SqlStorage {
        nodes: Vec::new(),
        lexemes: Vec::new(),
        decoded_text: SqlTextBuffer(String::new()),
        line_index: LineIndex {
            lines: Vec::new(),
            utf8_col_bytes: Vec::new(),
            #[cfg(test)]
            utf8_index_steps: 0_usize,
        },
        diagnostics: Vec::new(),
    }
}

/// Local tree-reader selection wired by the adapter factory.
pub(super) trait TreeSession<I, F, S> {
    /// Borrowed read-only syntax tree implementation for one parsed SQL file.
    type Tree<'a>: SyntaxTreeServicePort + From<SqlTreeInput<'a, I, F>>
    where
        Self: 'a,
        I: 'a,
        F: 'a,
        S: 'a;
}

/// SQL syntax-tree outbound adapter backed by `sqlparser`.
#[derive(Debug)]
pub(super) struct SyntaxTreeSqlparserTreeAdapter<I, F, S> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
    /// Shared zero-sized factory producing per-file `LexicalScopeServicePort` instances.
    scope_factory: F,
    /// Concrete per-file `LexicalScopeServicePort` type marker.
    scope_type: PhantomData<fn() -> S>,
}

impl<I, F, S> Clone for SyntaxTreeSqlparserTreeAdapter<I, F, S>
where
    I: Clone,
    F: Clone,
{
    fn clone(&self) -> Self {
        Self {
            instruments: self.instruments.clone(),
            scope_factory: self.scope_factory.clone(),
            scope_type: PhantomData,
        }
    }
}

impl<I: Instruments, F, S> SyntaxTreeSqlparserTreeAdapter<I, F, S> {
    /// Bind worker instruments and lexical scope factory once at adapter construction.
    pub(super) const fn new(instruments: I, scope_factory: F) -> Self {
        Self {
            instruments,
            scope_factory,
            scope_type: PhantomData,
        }
    }
}

impl<I, F, S> SyntaxTreeOutboundPort for SyntaxTreeSqlparserTreeAdapter<I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Storage = SqlStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(SqlPoint::Storage.into(), empty_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        String::from("sql:sqlparser_tree")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SqlSessionService<'a, I, F, S, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable storage.
pub(super) struct SqlSessionService<'a, I, F, S, C> {
    /// Owning adapter carrying instruments and scope factory.
    adapter: &'a SyntaxTreeSqlparserTreeAdapter<I, F, S>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local scratch storage.
    storage: &'a mut SqlStorage,
}

impl<'a, I, F, S, C>
    From<(
        &'a SyntaxTreeSqlparserTreeAdapter<I, F, S>,
        &'a mut C,
        &'a mut SqlStorage,
    )> for SqlSessionService<'a, I, F, S, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeSqlparserTreeAdapter<I, F, S>,
            &'a mut C,
            &'a mut SqlStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

impl<I, F, S, C> SyntaxTreeSessionServicePort for SqlSessionService<'_, I, F, S, C>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    C: TreeConsumerServicePort,
    Self: TreeSession<I, F, S>,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if SqlFileRecognition::from(file) == SqlFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let bytes = <&[u8]>::from(source);
        let Ok(full_text) = str::from_utf8(bytes) else {
            return Err(WalkError::Rejected);
        };
        let Offset(_) = schemas::validate_source_len(full_text.len())?;
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let Ok(bom_len) = u32::try_from(full_text.len() - body_text.len()) else {
            return Err(WalkError::Library);
        };
        let bom = Offset::from(bom_len);

        let parsed = self
            .adapter
            .instruments
            .measure(SqlPoint::Parse.into(), || {
                parse::parse_script(SqlSource(body_text), bom, self.storage)
            });
        let masks = match parsed {
            Ok(masks) => masks,
            Err(ParseFailure::SyntaxError) => {
                for &span in &self.storage.diagnostics {
                    self.consumer.syntax_diagnostic(span);
                }
                self.storage.diagnostics.clear();
                self.storage.diagnostics.shrink_to(64_usize);
                return Err(WalkError::Rejected);
            }
            Err(ParseFailure::LowerInvariant(_)) => {
                self.storage.diagnostics.clear();
                self.storage.diagnostics.shrink_to(64_usize);
                return Err(WalkError::Library);
            }
        };

        let view = <Self as TreeSession<I, F, S>>::Tree::from(SqlTreeInput {
            nodes: &self.storage.nodes,
            lexemes: &self.storage.lexemes,
            decoded_text: SqlSlice(self.storage.decoded_text.0.as_str()),
            diagnostics: &self.storage.diagnostics,
            source: SqlSource(body_text),
            bom,
            token_kinds: masks.present_tokens,
            adjacent_tokens: masks.adjacent_tokens,
            absent_nodes: masks.absent_nodes,
            instruments: &self.adapter.instruments,
            scope_factory: &self.adapter.scope_factory,
        });
        C::Walk::from((&mut *self.consumer, &view)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only `SyntaxTreeServicePort` view over one parsed SQL script.
pub(super) struct SqlTreeService<'a, I, F, S> {
    /// Borrowed flat AST node records.
    pub(super) nodes: &'a [SqlNodeRecord],
    /// Borrowed sorted lexical token table.
    lexemes: &'a [SqlLexeme],
    /// Lazily bucketed direct lexical tokens grouped by owning `SqlNode`.
    direct_tokens: OnceCell<LazySqlDirectTokens>,
    /// Borrowed decoded text buffer.
    pub(super) decoded_text: SqlSlice<'a>,
    /// Borrowed syntax diagnostic spans.
    diagnostics: &'a [ByteSpan],
    /// Borrowed UTF-8 SQL text after optional BOM.
    source: SqlSource<'a>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Exact lexical token-kind bitset observed during tokenization.
    token_kinds: KindMask,
    /// Sound consecutive-token bitset observed during tokenization.
    adjacent_tokens: KindMask,
    /// Exact absent AST production-kind bitset for this file.
    absent_nodes: KindMask,
    /// Worker instrumentation kit.
    pub(super) instruments: &'a I,
    /// Shared lexical scope service factory.
    pub(super) scope_factory: &'a F,
    /// Lazily materialized SQL raw comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily materialized pure SQL lexical scope service and O(1) declaration anchors.
    bindings: OnceCell<SqlBindings<S>>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<ShapeBuffer>,
}

impl<'a, I, F, S> From<SqlTreeInput<'a, I, F>> for SqlTreeService<'a, I, F, S> {
    fn from(input: SqlTreeInput<'a, I, F>) -> Self {
        Self {
            nodes: input.nodes,
            lexemes: input.lexemes,
            direct_tokens: OnceCell::new(),
            decoded_text: input.decoded_text,
            diagnostics: input.diagnostics,
            source: input.source,
            bom: input.bom,
            token_kinds: input.token_kinds,
            adjacent_tokens: input.adjacent_tokens,
            absent_nodes: input.absent_nodes,
            instruments: input.instruments,
            scope_factory: input.scope_factory,
            comments: OnceCell::new(),
            bindings: OnceCell::new(),
            expr_key_scratch: RefCell::new(ShapeBuffer(String::new())),
        }
    }
}

impl<I, F, S> SqlTreeService<'_, I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    /// Retrieve a node record by dense `SqlNode` handle.
    #[inline]
    fn record(&self, node: SqlNode) -> RecordLookup<'_> {
        match self
            .nodes
            .get(usize::try_from(node.0).unwrap_or(usize::MAX))
        {
            Some(rec) => RecordLookup::Found(rec),
            None => RecordLookup::Absent,
        }
    }

    /// Lazily resolve the shared SQL lexical scope service and O(1) anchor map once per file.
    fn ensure_bindings(&self) -> &SqlBindings<S> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(SqlPoint::Scope.into(), || {
                let root_span = self.nodes.first().map_or(
                    ByteSpan {
                        start: self.bom,
                        end: self.bom,
                    },
                    |rec| rec.span,
                );
                let scope_svc = (self.scope_factory)(self.instruments.clone(), root_span);
                scope::collect_bindings(scope_svc, self.nodes, self.decoded_text)
            })
        })
    }
}

impl<I, F, S> SyntaxTreeServicePort for SqlTreeService<'_, I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Node = SqlNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = SqlPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        SqlNode(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        match self.record(node) {
            RecordLookup::Found(rec) => record_facts(rec),
            RecordLookup::Absent => NodeFacts {
                kind: syntax_types::kind_bits(Kind::Node(Node::Script)),
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: self.bom,
                    end: self.bom,
                },
            },
        }
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        match self.record(node) {
            RecordLookup::Found(rec) => syntax_types::kind_bits(Kind::Node(rec.kind)),
            RecordLookup::Absent => syntax_types::kind_bits(Kind::Node(Node::Script)),
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        match self.record(node) {
            RecordLookup::Found(rec) => schemas::node_is_leaf(rec.kind),
            RecordLookup::Absent => Flag::Raised,
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        let RecordLookup::Found(rec) = self.record(node) else {
            return SiblingEdges::Neither;
        };
        match (rec.prev_sibling, rec.next_sibling) {
            (NodeLink::None, NodeLink::None) => SiblingEdges::Neither,
            (NodeLink::None, NodeLink::Node(_)) => SiblingEdges::NoPrev,
            (NodeLink::Node(_), NodeLink::None) => SiblingEdges::NoNext,
            (NodeLink::Node(_), NodeLink::Node(_)) => SiblingEdges::Both,
        }
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        match self.record(node) {
            RecordLookup::Found(rec) => rec.operator,
            RecordLookup::Absent => NodeOperator::Absent,
        }
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let mut cursor = match self.record(node) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            out.push(child);
            cursor = match self.record(child) {
                RecordLookup::Found(rec) => rec.next_sibling,
                RecordLookup::Absent => NodeLink::None,
            };
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let mut cursor = match self.record(node) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            let RecordLookup::Found(rec) = self.record(child) else {
                break;
            };
            if rec.field == field {
                out.push(child);
            }
            cursor = rec.next_sibling;
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let mut matched = SingleFieldMatch::Absent;
        let mut cursor = match self.record(node) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            let RecordLookup::Found(rec) = self.record(child) else {
                break;
            };
            if rec.field == field {
                match matched {
                    SingleFieldMatch::Absent => matched = SingleFieldMatch::Single(child),
                    SingleFieldMatch::Single(_) => return FieldChild::Multiple,
                }
            }
            cursor = rec.next_sibling;
        }
        match matched {
            SingleFieldMatch::Absent => FieldChild::Absent,
            SingleFieldMatch::Single(found) => FieldChild::Single(found),
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let bucketed = self
            .direct_tokens
            .get_or_init(|| tokens::bucket_direct_tokens(self.nodes, self.lexemes));
        let Some(&range) = bucketed
            .ranges
            .get(usize::try_from(node.0).unwrap_or(usize::MAX))
        else {
            return;
        };
        let start = usize::try_from(range.start.0).unwrap_or(0_usize);
        let end = usize::try_from(range.end.0).unwrap_or(0_usize);
        let Some(slice) = bucketed.tokens.get(start..end) else {
            return;
        };
        tokens::filter_slice(slice, selection, out);
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        if let RecordLookup::Found(rec) = self.record(node) {
            tokens::push_span_lexemes(self.lexemes, rec.span, selection, out);
        }
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        tokens::push_lexemes(self.lexemes, selection, out);
    }

    #[inline]
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        if property == SyntaxProperty::ExpressionKey {
            return Ok(facts::with_expression_key_bytes(
                node,
                self.nodes,
                self.decoded_text,
                self.source,
                self.bom,
                &self.expr_key_scratch,
                inspect,
            ));
        }
        if let DecodedLookup::Found(text) =
            facts::borrowed_text_fact(node, self.nodes, self.decoded_text, property)
        {
            return Ok(FactBytesMatch::Found(inspect(text.0.as_bytes())));
        }
        match self.fact(node, property)? {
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

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        match property {
            SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::ExpressionPure => Ok(facts::node_local_fact(
                node,
                self.nodes,
                self.decoded_text,
                self.source,
                self.bom,
                property,
            )
            .unwrap_or(SyntaxValue::Absent)),
            SyntaxProperty::ScopeId
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDepth => {
                let RecordLookup::Found(rec) = self.record(node) else {
                    return Ok(SyntaxValue::Absent);
                };
                Ok(self.ensure_bindings().scope.query(rec.span, property))
            }
            SyntaxProperty::BindingState => {
                let RecordLookup::Found(rec) = self.record(node) else {
                    return Ok(SyntaxValue::Absent);
                };
                let table = self.ensure_bindings();
                let value = table.scope.query(rec.span, SyntaxProperty::BindingState);
                if value == SyntaxValue::BindingState(BindingState::AlternativeDeclarations)
                    && table.scope.query(rec.span, SyntaxProperty::BindingAccess)
                        == SyntaxValue::BindingAccess(BindingAccess::Declaration)
                    && table.scope.semantic_anchor(SemanticAnchorQuery {
                        span: rec.span,
                        edge: SemanticEdge::Declaration,
                    }) == AnchorSpan::Found(rec.span)
                {
                    return Ok(SyntaxValue::BindingState(BindingState::UniqueDeclaration));
                }
                Ok(value)
            }
            SyntaxProperty::BindingDeclaration => {
                let RecordLookup::Found(rec) = self.record(node) else {
                    return Ok(SyntaxValue::Absent);
                };
                let AnchorSpan::Found(decl_span) =
                    self.ensure_bindings()
                        .scope
                        .semantic_anchor(SemanticAnchorQuery {
                            span: rec.span,
                            edge: SemanticEdge::Declaration,
                        })
                else {
                    return Ok(SyntaxValue::Absent);
                };
                Ok(SyntaxValue::Number(
                    i64::from(u32::from(decl_span.start)).into(),
                ))
            }
            SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericExact
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::ConstantKey
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::FlowPath
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternReference => Err(WalkError::Unsupported),
        }
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        let RecordLookup::Found(rec) = self.record(owner) else {
            return Ok(SyntaxValue::Absent);
        };
        if token.span.start < rec.span.start || token.span.end > rec.span.end {
            return Ok(SyntaxValue::Absent);
        }
        if facts::is_supported_token_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        Ok(
            facts::token_fact(token, self.source, self.bom, property)
                .unwrap_or(SyntaxValue::Absent),
        )
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
        out.extend_from_slice(self.diagnostics);
    }

    #[inline]
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Supported(self.absent_nodes)
    }

    #[inline]
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::supported(self.token_kinds, self.adjacent_tokens)
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.token_kinds[kind]
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(SqlPoint::Comments.into(), || {
                comments::collect_comments(self.lexemes, self.source, self.bom)
            })
        })
    }

    #[inline]
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    #[inline]
    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>) {
        out.clear();
    }

    #[inline]
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    #[inline]
    fn binding_nodes(&self, _filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        out.clear();
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let SqlNode(_) = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let RecordLookup::Found(rec) = self.record(node) else {
            return NodeLookup::Absent;
        };
        let table = self.ensure_bindings();
        let AnchorSpan::Found(target_span) = table.scope.semantic_anchor(SemanticAnchorQuery {
            span: rec.span,
            edge,
        }) else {
            return NodeLookup::Absent;
        };
        let Some(&target) = table.anchors.get(&target_span) else {
            return NodeLookup::Absent;
        };
        if edge == SemanticEdge::Declaration && target == node {
            return NodeLookup::Absent;
        }
        NodeLookup::Found(target)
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
        scope::push_ancestors(target, self.nodes, ancestors);
        NodeLookup::Found(target)
    }

    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
}
