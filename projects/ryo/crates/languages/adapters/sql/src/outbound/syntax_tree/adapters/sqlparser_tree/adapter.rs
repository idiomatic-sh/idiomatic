//! `SyntaxTreeOutboundPort`, `SyntaxTreeServicePort`, and `PreorderWalkServicePort` over `sqlparser`.

use super::constants::{BOM, WALK_STACK_INIT_CAP};
use super::passes::{comments, facts, parse, scope, tokens};
use super::schemas;
use super::types::{
    FrameLeave, NodeLink, RecordLookup, SingleFieldMatch, SqlBindings, SqlLexeme, SqlNode,
    SqlNodeRecord, SqlPoint, SqlSlice, SqlSource, SqlStorage, SqlTreeInput, WalkFrame,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind, SqlFileRecognition};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use core::marker::PhantomData;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{AnchorSpan, SemanticAnchorQuery};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, FlowDemand, KindMask, NodeFacts, NodeInterest, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
    WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty, TokenDemand,
};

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
            .measure(SqlPoint::Storage.into(), SqlStorage::default)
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
        demand: TokenDemand,
        flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        match flow {
            FlowDemand::Dormant | FlowDemand::Active => {}
        }
        if SqlFileRecognition::from(file) == SqlFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let bytes = <&[u8]>::from(source);
        let Ok(full_text) = str::from_utf8(bytes) else {
            return Err(WalkError::Rejected);
        };
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let bom_len = u32::try_from(full_text.len().saturating_sub(body_text.len()))
            .unwrap_or(u32::MAX);
        let bom = Offset::from(bom_len);

        let parsed = self.adapter.instruments.measure(SqlPoint::Parse.into(), || {
            parse::parse_script(SqlSource(body_text), bom, self.storage)
        });
        let Ok(token_kinds) = parsed else {
            for &span in &self.storage.diagnostics {
                self.consumer.syntax_diagnostic(span);
            }
            self.storage.diagnostics.clear();
            return Err(WalkError::Rejected);
        };

        let active_mask = if demand == TokenDemand::WithTokens {
            token_kinds
        } else {
            KindMask::default()
        };
        let view = <Self as TreeSession<I, F, S>>::Tree::from(SqlTreeInput {
            nodes: &self.storage.nodes,
            lexemes: &self.storage.lexemes,
            decoded_text: SqlSlice(self.storage.decoded_text.0.as_str()),
            diagnostics: &self.storage.diagnostics,
            source: SqlSource(body_text),
            bom,
            demand,
            token_kinds: active_mask,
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
    /// Borrowed decoded text buffer.
    pub(super) decoded_text: SqlSlice<'a>,
    /// Borrowed syntax diagnostic spans.
    diagnostics: &'a [ByteSpan],
    /// Borrowed UTF-8 SQL text after optional BOM.
    source: SqlSource<'a>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Caller's lexical token demand.
    demand: TokenDemand,
    /// Exact lexical token-kind bitset when `demand == WithTokens`.
    token_kinds: KindMask,
    /// Worker instrumentation kit.
    pub(super) instruments: &'a I,
    /// Shared lexical scope service factory.
    pub(super) scope_factory: &'a F,
    /// Lazily materialized SQL raw comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily materialized pure SQL lexical scope service and O(1) declaration anchors.
    bindings: OnceCell<SqlBindings<S>>,
}

impl<'a, I, F, S> From<SqlTreeInput<'a, I, F>> for SqlTreeService<'a, I, F, S> {
    fn from(input: SqlTreeInput<'a, I, F>) -> Self {
        Self {
            nodes: input.nodes,
            lexemes: input.lexemes,
            decoded_text: input.decoded_text,
            diagnostics: input.diagnostics,
            source: input.source,
            bom: input.bom,
            demand: input.demand,
            token_kinds: input.token_kinds,
            instruments: input.instruments,
            scope_factory: input.scope_factory,
            comments: OnceCell::new(),
            bindings: OnceCell::new(),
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
        match self.nodes.get(usize::try_from(node.0).unwrap_or(usize::MAX)) {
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

/// Bound preorder traversal session pairing `SqlTreeService` with one engine visitor.
pub(crate) struct SqlPreorderWalkService<'a, T, V> {
    /// Borrowed SQL syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for SqlPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, F, S, V> PreorderWalkServicePort
    for SqlPreorderWalkService<'_, SqlTreeService<'_, I, F, S>, V>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    V: PreorderVisitorServicePort<SqlNode>,
{
    fn run(self) -> Result<(), WalkError> {
        if self.tree.nodes.is_empty() {
            return Ok(());
        }
        let mut stack: Vec<WalkFrame> = Vec::with_capacity(WALK_STACK_INIT_CAP);
        let mut current = NodeLink::Node(self.tree.root());
        loop {
            match current {
                NodeLink::Node(node) => {
                    let RecordLookup::Found(rec) = self.tree.record(node) else {
                        current = NodeLink::None;
                        continue;
                    };
                    let kind = syntax_types::kind_bits(Kind::Node(rec.kind));
                    let leaf = schemas::node_is_leaf(rec.kind);
                    let next_sibling = rec.next_sibling;
                    let first_child = rec.first_child;
                    match self.visitor.interest(kind) {
                        NodeInterest::SkipSubtree => {
                            current = next_sibling;
                        }
                        NodeInterest::DescendOnly => {
                            if leaf == Flag::Lowered && first_child != NodeLink::None {
                                stack.push(WalkFrame {
                                    next: next_sibling,
                                    leave: FrameLeave::None,
                                });
                                current = first_child;
                            } else {
                                current = next_sibling;
                            }
                        }
                        NodeInterest::AncestorsOnly if leaf == Flag::Raised => {
                            current = next_sibling;
                        }
                        NodeInterest::Visit if leaf == Flag::Raised => {
                            self.visitor.visit_leaf(node, self.tree.node(node))?;
                            current = next_sibling;
                        }
                        NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                            let node_facts = self.tree.node(node);
                            if self.visitor.enter(node, node_facts)? == WalkDecision::Descend {
                                if first_child == NodeLink::None {
                                    self.visitor.leave(node);
                                    current = next_sibling;
                                } else {
                                    stack.push(WalkFrame {
                                        next: next_sibling,
                                        leave: FrameLeave::Leave(node),
                                    });
                                    current = first_child;
                                }
                            } else {
                                current = next_sibling;
                            }
                        }
                    }
                }
                NodeLink::None => {
                    let Some(frame) = stack.pop() else {
                        break;
                    };
                    if let FrameLeave::Leave(done) = frame.leave {
                        self.visitor.leave(done);
                    }
                    current = frame.next;
                }
            }
        }
        Ok(())
    }
}

impl<I, F, S> SyntaxTreeServicePort for SqlTreeService<'_, I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static, {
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
        let RecordLookup::Found(rec) = self.record(node) else {
            return NodeFacts {
                kind: syntax_types::kind_bits(Kind::Node(Node::Script)),
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: self.bom,
                    end: self.bom,
                },
            };
        };
        let tag = match rec.operator {
            NodeOperator::Absent => OperatorTag::Absent,
            NodeOperator::Present { kind, .. } => OperatorTag::Kind(kind),
        };
        NodeFacts {
            kind: syntax_types::kind_bits(Kind::Node(rec.kind)),
            field: rec.field,
            tag,
            span: rec.span,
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
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        tokens::direct_tokens(node, self.nodes, self.lexemes, selection, out);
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
        match property {
            SyntaxProperty::StaticName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder => {
                Ok(facts::token_fact(token, self.source, self.bom, property)
                    .unwrap_or(SyntaxValue::Absent))
            }
            SyntaxProperty::QualifiedName
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::ExpressionPure
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericExact
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::ScopeId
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

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
        out.extend_from_slice(self.diagnostics);
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.demand == TokenDemand::NodesOnly {
            Flag::Lowered
        } else {
            self.token_kinds[kind]
        }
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
    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let SqlNode(_) = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        track_ancestors: Flag,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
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
        if track_ancestors == Flag::Raised {
            scope::push_ancestors(target, self.nodes, ancestors);
        }
        NodeLookup::Found(target)
    }
}
