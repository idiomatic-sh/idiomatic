//! `SyntaxTreeOutboundPort`, `SyntaxTreeServicePort`, and `PreorderWalkServicePort` over `sqlparser`.

use super::constants::{BOM, PROVIDER_IDENTITY, WALK_STACK_INIT_CAP};
use super::passes::tree::{self, SqlEnterStep};
use super::passes::{comments, facts, parse, scope, tokens};
use super::schemas;
use super::types::{
    DecodedLookup, FrameLeave, LazySqlDirectTokens, NodeLink, ParseFailure, RecordLookup,
    ShapeBuffer, SqlBindings, SqlLexeme, SqlNode, SqlNodeRecord, SqlPoint, SqlSlice, SqlSource,
    SqlStorage, SqlTreeInput, StructuralDepth, WalkFrame,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind, SqlFileRecognition};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use core::marker::PhantomData;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    KindMask, NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag,
    ScopedDirectiveList, SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList,
    TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};

/// Maximum retained capacity for the per-file `ExpressionKey` scratch buffer.
const EXPR_KEY_SCRATCH_CAP: usize = 4_096_usize;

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
            .measure(SqlPoint::Storage.into(), tree::empty_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(SqlPoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments.measure(SqlPoint::Identity.into(), || {
            NameText::from(PROVIDER_IDENTITY)
        })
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
        TreeSessionContext<'a, C, SqlStorage>,
    )> for SqlSessionService<'a, I, F, S, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeSqlparserTreeAdapter<I, F, S>,
            TreeSessionContext<'a, C, SqlStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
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
                if self.storage.diagnostics.capacity() > 64_usize {
                    self.storage.diagnostics.shrink_to(64_usize);
                }
                return Err(WalkError::Rejected);
            }
            Err(ParseFailure::LowerInvariant(_)) => {
                self.storage.diagnostics.clear();
                if self.storage.diagnostics.capacity() > 64_usize {
                    self.storage.diagnostics.shrink_to(64_usize);
                }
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
        let mut structural_only_depth = StructuralDepth(0_usize);
        let mut current = NodeLink::Node(self.tree.root());
        loop {
            match current {
                NodeLink::Node(node) => {
                    let RecordLookup::Found(rec) = tree::record(self.tree.nodes, node) else {
                        current = NodeLink::None;
                        continue;
                    };
                    let kind = syntax_types::kind_bits(Kind::Node(rec.kind));
                    let leaf = schemas::node_is_leaf(rec.kind);
                    let next_sibling = rec.next_sibling;
                    let first_child = rec.first_child;
                    let interest = if structural_only_depth.0 > 0_usize {
                        self.visitor.structural_interest(kind)
                    } else {
                        self.visitor.interest(kind)
                    };
                    current = match interest {
                        NodeInterest::SkipSubtree => next_sibling,
                        NodeInterest::DescendOnly => {
                            if leaf == Flag::Lowered && first_child != NodeLink::None {
                                stack.push(WalkFrame {
                                    next: next_sibling,
                                    leave: FrameLeave::None,
                                });
                                first_child
                            } else {
                                next_sibling
                            }
                        }
                        NodeInterest::AncestorsOnly if leaf == Flag::Raised => next_sibling,
                        NodeInterest::Visit if leaf == Flag::Raised => {
                            self.visitor.visit_leaf(node, tree::record_facts(rec))?;
                            next_sibling
                        }
                        NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                            let decision = if interest == NodeInterest::Visit {
                                self.visitor.enter(node, tree::record_facts(rec))?
                            } else {
                                self.visitor.enter_ancestor(node, kind)?
                            };
                            match tree::sql_decision_step(decision, node, structural_only_depth) {
                                SqlEnterStep::Skip => next_sibling,
                                SqlEnterStep::Descend { leave, depth } => {
                                    if first_child == NodeLink::None {
                                        self.visitor.leave(node);
                                        next_sibling
                                    } else {
                                        structural_only_depth = depth;
                                        stack.push(WalkFrame {
                                            next: next_sibling,
                                            leave,
                                        });
                                        first_child
                                    }
                                }
                            }
                        }
                    };
                }
                NodeLink::None => {
                    let Some(frame) = stack.pop() else {
                        break;
                    };
                    match frame.leave {
                        FrameLeave::None => {}
                        FrameLeave::Leave(done) => self.visitor.leave(done),
                        FrameLeave::LeaveStructural(done) => {
                            structural_only_depth =
                                StructuralDepth(structural_only_depth.0.saturating_sub(1_usize));
                            self.visitor.leave(done);
                        }
                    }
                    current = frame.next;
                }
            }
        }
        Ok(())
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
    /// Take the reusable expression-key scratch buffer out of interior-mutable storage.
    #[inline]
    fn take_expr_key_scratch(&self) -> ShapeBuffer {
        let mut slot = self.expr_key_scratch.borrow_mut();
        ShapeBuffer(core::mem::take(&mut slot.0))
    }

    /// Return the expression-key scratch buffer to storage while capping retained capacity.
    #[inline]
    fn restore_expr_key_scratch(&self, mut buf: ShapeBuffer) {
        if buf.0.capacity() > EXPR_KEY_SCRATCH_CAP {
            buf.0.clear();
            buf.0.shrink_to(EXPR_KEY_SCRATCH_CAP);
        }
        let mut slot = self.expr_key_scratch.borrow_mut();
        if buf.0.capacity() >= slot.0.capacity() {
            slot.0 = buf.0;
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
                let mut bindings = SqlBindings {
                    scope: (self.scope_factory)(self.instruments.clone(), root_span),
                    anchors: FxHashMap::with_hasher(FxBuildHasher),
                };
                for action in scope::collect_scope_actions(self.nodes, self.decoded_text) {
                    bindings.apply_action(action);
                }
                bindings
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
        match tree::record(self.nodes, node) {
            RecordLookup::Found(rec) => tree::record_facts(rec),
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
        match tree::record(self.nodes, node) {
            RecordLookup::Found(rec) => syntax_types::kind_bits(Kind::Node(rec.kind)),
            RecordLookup::Absent => syntax_types::kind_bits(Kind::Node(Node::Script)),
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        match tree::record(self.nodes, node) {
            RecordLookup::Found(rec) => schemas::node_is_leaf(rec.kind),
            RecordLookup::Absent => Flag::Raised,
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        tree::sibling_edges(self.nodes, node)
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        match tree::record(self.nodes, node) {
            RecordLookup::Found(rec) => rec.operator,
            RecordLookup::Absent => NodeOperator::Absent,
        }
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        tree::children(self.nodes, node, &mut out.0);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        tree::field_children(self.nodes, node, field, &mut out.0);
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        tree::field_child(self.nodes, node, field)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let bucketed = self
            .direct_tokens
            .get_or_init(|| tokens::bucket_direct_tokens(self.nodes, self.lexemes));
        let Some(&range) = bucketed.ranges.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let start = schemas::u32_to_usize(range.start.0);
        let end = schemas::u32_to_usize(range.end.0);
        let Some(slice) = bucketed.tokens.get(start..end) else {
            return;
        };
        tokens::filter_slice(slice, selection, &mut out.0);
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        if let RecordLookup::Found(rec) = tree::record(self.nodes, node) {
            let effective = if span.end > span.start {
                ByteSpan {
                    start: rec.span.start.max(span.start),
                    end: rec.span.end.min(span.end),
                }
            } else {
                rec.span
            };
            tokens::push_span_lexemes(self.lexemes, effective, selection, &mut out.0);
        }
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        tokens::push_lexemes(self.lexemes, selection, &mut out.0);
    }

    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if property == SyntaxProperty::ExpressionKey {
            if self.nodes.get(schemas::u32_to_usize(node.0)).is_none() {
                return Ok(SyntaxFactBytes::Absent);
            }
            let mut buf = self.take_expr_key_scratch();
            buf.0.clear();
            facts::write_expression_key(
                node,
                self.nodes,
                self.decoded_text,
                self.source,
                self.bom,
                &mut buf,
            );
            let outcome = SyntaxFactBytes::from(buf.0.as_str());
            self.restore_expr_key_scratch(buf);
            return Ok(outcome);
        }
        if let DecodedLookup::Found(text) =
            facts::borrowed_text_fact(node, self.nodes, self.decoded_text, property)
        {
            return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                text.0.as_bytes(),
            )));
        }
        match self.fact(node, property)? {
            SyntaxValue::Text(text) => Ok(SyntaxFactBytes::Text(text)),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Ok(SyntaxFactBytes::Absent),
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
                let RecordLookup::Found(rec) = tree::record(self.nodes, node) else {
                    return Ok(SyntaxValue::Absent);
                };
                Ok(self.ensure_bindings().scope.query(rec.span, property))
            }
            SyntaxProperty::BindingState => {
                let RecordLookup::Found(rec) = tree::record(self.nodes, node) else {
                    return Ok(SyntaxValue::Absent);
                };
                Ok(self.ensure_bindings().binding_state(rec.span))
            }
            SyntaxProperty::BindingDeclaration => {
                let RecordLookup::Found(rec) = tree::record(self.nodes, node) else {
                    return Ok(SyntaxValue::Absent);
                };
                Ok(self.ensure_bindings().binding_declaration(rec.span))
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
        let RecordLookup::Found(rec) = tree::record(self.nodes, owner) else {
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

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
        out.0.extend_from_slice(self.diagnostics);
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
    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }

    #[inline]
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    #[inline]
    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        match filter {
            BindingNodeFilter::ZeroRead
            | BindingNodeFilter::ZeroValueRead
            | BindingNodeFilter::SingleRead
            | BindingNodeFilter::Unbound
            | BindingNodeFilter::AlternativeDeclarations
            | BindingNodeFilter::Shadowed
            | BindingNodeFilter::WriteWithoutRead
            | BindingNodeFilter::AllBindings => out.0.clear(),
        }
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let SqlNode(_) = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let RecordLookup::Found(rec) = tree::record(self.nodes, node) else {
            return NodeLookup::Absent;
        };
        self.ensure_bindings().resolve_edge(node, rec.span, edge)
    }

    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let NodeLookup::Found(target) = self.semantic_edge(node, edge) else {
            return NodeLookup::Absent;
        };
        scope::push_ancestors(target, self.nodes, &mut ancestors.0);
        NodeLookup::Found(target)
    }

    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
}
