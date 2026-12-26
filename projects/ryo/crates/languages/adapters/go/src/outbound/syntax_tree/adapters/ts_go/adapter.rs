//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `tree-sitter-go`.

use super::constants::{BOM, WALK_STACK_INIT_CAP};
use super::passes::{bindings, children, literals, qualified, tokens};
use super::schemas;
use super::types::{
    CursorStep, FrameLeave, GoBindings, GoGrammarTables, GoNode, MappedNode, ParserSlot,
    QualifiedTable, ScopeEvent, SourceText, SpanKey, TsGoPoint, TsGoStorage, TsGoTreeInput,
    TsGoViewSpec, WalkStep,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, GoFileRecognition, Kind};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use core::marker::PhantomData;
use core::num::NonZeroUsize;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, NamespaceId, RefSpec,
    SemanticAnchorQuery, SymbolResolution,
};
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
use std::sync::Arc;
use tree_sitter::{Node as TsNode, Parser};

/// Single lexical namespace for Go declarations in a block.
const GO_NAMESPACE: NamespaceId = NamespaceId(0);

/// Internal view-binding contract mapping `TsGoSessionService` to its borrowed tree view.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed Go file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;

    /// Bind one parsed Go tree into the session's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&self, spec: TsGoViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast;
}

/// Zero-shadow-tree Go syntax-tree outbound adapter.
pub(super) struct SyntaxTreeTsGoAdapter<I, F, S> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
    /// Shared O(1) grammar lookup tables built once at adapter construction.
    tables: Arc<GoGrammarTables>,
    /// Shared factory callback producing per-file `LexicalScopeServicePort` instances.
    make_scope: F,
    /// Marker tying the adapter to its `LexicalScopeServicePort` type.
    scope: PhantomData<fn() -> S>,
}

impl<I: Clone, F: Clone, S> Clone for SyntaxTreeTsGoAdapter<I, F, S> {
    fn clone(&self) -> Self {
        Self {
            instruments: self.instruments.clone(),
            tables: Arc::clone(&self.tables),
            make_scope: self.make_scope.clone(),
            scope: PhantomData,
        }
    }
}

impl<I, F, S> SyntaxTreeTsGoAdapter<I, F, S>
where
    I: Instruments,
{
    /// Bind worker instruments, shared lookup tables, and lexical scope factory once.
    pub(super) const fn new(instruments: I, tables: Arc<GoGrammarTables>, make_scope: F) -> Self {
        Self {
            instruments,
            tables,
            make_scope,
            scope: PhantomData,
        }
    }
}

impl<I, F, S> SyntaxTreeOutboundPort for SyntaxTreeTsGoAdapter<I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Storage = TsGoStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TsGoPoint::Storage.into(), TsGoStorage::default)
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TsGoSessionService<'a, I, F, S, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable `tree_sitter::Parser`.
pub(super) struct TsGoSessionService<'a, I, F, S, C> {
    /// Owning adapter carrying instruments and lookup tables.
    adapter: &'a SyntaxTreeTsGoAdapter<I, F, S>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local parser storage.
    storage: &'a mut TsGoStorage,
}

impl<'a, I, F, S, C>
    From<(
        &'a SyntaxTreeTsGoAdapter<I, F, S>,
        &'a mut C,
        &'a mut TsGoStorage,
    )> for TsGoSessionService<'a, I, F, S, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeTsGoAdapter<I, F, S>,
            &'a mut C,
            &'a mut TsGoStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

impl<'a, I, F, S, C> SyntaxTreeViewServicePort<'a> for TsGoSessionService<'a, I, F, S, C>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type View<'ast>
        = TsGoTreeService<'ast, I, F, S>
    where
        'a: 'ast;

    fn view<'ast>(&self, spec: TsGoViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(TsGoTreeInput {
            root: spec.root,
            source: spec.source,
            bom: spec.bom,
            demand: spec.demand,
            tables: &self.adapter.tables,
            instruments: &self.adapter.instruments,
            make_scope: &self.adapter.make_scope,
            token_kinds: spec.token_kinds,
        })
    }
}

/// Obtain or initialize the reusable `tree-sitter-go` parser inside worker storage.
fn ensure_parser(storage: &mut TsGoStorage) -> Result<&mut Parser, WalkError> {
    if matches!(storage.parser, ParserSlot::Uninitialized) {
        let mut parser = Parser::new();
        if parser.set_language(&schemas::go_language()).is_err() {
            return Err(WalkError::Library);
        }
        storage.parser = ParserSlot::Ready(parser);
    }
    match &mut storage.parser {
        ParserSlot::Ready(parser) => Ok(parser),
        ParserSlot::Uninitialized => Err(WalkError::Library),
    }
}

/// Reset parser state between files so worker storage stays bounded.
fn reset_storage(storage: &mut TsGoStorage) {
    if let ParserSlot::Ready(parser) = &mut storage.parser {
        parser.reset();
    }
}

impl<I, F, S, C> SyntaxTreeSessionServicePort for TsGoSessionService<'_, I, F, S, C>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    C: TreeConsumerServicePort,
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
        if GoFileRecognition::from(file) == GoFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let Ok(full_text) = str::from_utf8(source.into()) else {
            return Err(WalkError::Rejected);
        };
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let Ok(bom_len) = u32::try_from(full_text.len() - body_text.len()) else {
            return Err(WalkError::Library);
        };
        let bom = Offset::from(bom_len);

        let parsed = {
            let parser = ensure_parser(self.storage)?;
            self.adapter
                .instruments
                .measure(TsGoPoint::Parse.into(), || parser.parse(body_text, None))
        };
        let Some(tree) = parsed else {
            reset_storage(self.storage);
            return Err(WalkError::Library);
        };
        let root = tree.root_node();
        if root.has_error() {
            let mut spans = Vec::new();
            schemas::collect_parse_errors(root, bom, &mut spans);
            for span in spans {
                self.consumer.syntax_diagnostic(span);
            }
            drop(tree);
            reset_storage(self.storage);
            return Err(WalkError::Rejected);
        }

        let token_kinds = if demand == TokenDemand::WithTokens {
            tokens::collect_token_kinds(root, SourceText(body_text), &self.adapter.tables)
        } else {
            KindMask::default()
        };
        let view = self.view(TsGoViewSpec {
            root,
            source: SourceText(body_text),
            bom,
            demand,
            token_kinds,
        });
        let walk_result = C::Walk::from((&mut *self.consumer, &view)).run();
        drop(view);
        drop(tree);
        reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one live `tree_sitter::Tree`.
pub(super) struct TsGoTreeService<'ast, I, F, S> {
    /// Root `source_file` node handle.
    root: TsNode<'ast>,
    /// Borrowed UTF-8 Go source text (after optional BOM).
    source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Caller's lexical token demand.
    demand: TokenDemand,
    /// Shared O(1) `tree-sitter-go` lookup tables.
    tables: &'ast Arc<GoGrammarTables>,
    /// Exclusive worker instrumentation kit.
    instruments: &'ast I,
    /// Shared lexical scope factory callback.
    make_scope: &'ast F,
    /// Exact bitset of lexical token kinds when `demand == WithTokens`.
    token_kinds: KindMask,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily resolved scope-aware import-qualified names.
    qualified: OnceCell<QualifiedTable>,
    /// Lazily resolved lexical scopes, symbol read/write counts, and O(1) declaration anchors.
    bindings: OnceCell<GoBindings<'ast, S>>,
}

impl<'ast, I, F, S> From<TsGoTreeInput<'ast, I, F>> for TsGoTreeService<'ast, I, F, S> {
    fn from(input: TsGoTreeInput<'ast, I, F>) -> Self {
        Self {
            root: input.root,
            source: input.source,
            bom: input.bom,
            demand: input.demand,
            tables: input.tables,
            instruments: input.instruments,
            make_scope: input.make_scope,
            token_kinds: input.token_kinds,
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings: OnceCell::new(),
        }
    }
}

impl<'ast, I, F, S> TsGoTreeService<'ast, I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    /// Map a `tree_sitter::Node` to its Ryo `KindBits` in O(1).
    #[inline]
    fn kind_bits_of(&self, node: TsNode<'ast>) -> KindBits {
        match self.tables.node_by_id.get(usize::from(node.kind_id())) {
            Some(&MappedNode::Known(kind)) => syntax_types::kind_bits(Kind::Node(kind)),
            Some(&MappedNode::NotNode) | None => syntax_types::kind_bits(Kind::Extra(Extra::Error)),
        }
    }

    /// Build `NodeFacts` for `go_node`.
    #[inline]
    fn facts_of(&self, go_node: GoNode<'ast>) -> NodeFacts {
        NodeFacts {
            kind: self.kind_bits_of(go_node.inner),
            field: go_node.field,
            tag: tokens::operator_tag(go_node.inner, self.bom, self.tables),
            span: schemas::node_span(go_node.inner, self.bom),
        }
    }

    /// Lazily construct or borrow the shared lexical scope table and O(1) declaration anchors.
    fn ensure_bindings(&self) -> &GoBindings<'ast, S> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(TsGoPoint::Bindings.into(), || {
                let root_span = schemas::node_span(self.root, self.bom);
                let plan =
                    bindings::collect_binding_plan(self.root, self.source, self.bom, self.tables);
                let mut scope = (self.make_scope)(self.instruments.clone(), root_span);
                for event in plan.events {
                    match event {
                        ScopeEvent::PushScope(span) => {
                            let LexicalScopeId(_) = scope.push_scope(span);
                        }
                        ScopeEvent::PopScope => {
                            let LexicalScopeId(_) = scope.pop_scope();
                        }
                        ScopeEvent::RecordNodeScope(span) => scope.record_node_scope(span),
                        ScopeEvent::Declare {
                            name,
                            kind,
                            decl_span,
                            node_span,
                        } => match scope.declare(DeclSpec {
                            namespace: GO_NAMESPACE,
                            name: NameText::from(name.as_ref()),
                            kind: NameText::from(<&'static str>::from(kind)),
                            decl_span,
                            node_span,
                            placement: DeclPlacement::CurrentScope,
                        }) {
                            DeclOutcome::Primary(_) | DeclOutcome::Redeclared(_) => {}
                        },
                        ScopeEvent::RecordRef {
                            name,
                            span,
                            access,
                            builtin,
                        } => match scope.record_ref(RefSpec {
                            namespace: GO_NAMESPACE,
                            name: NameText::from(name.0),
                            span,
                            access,
                            builtin,
                        }) {
                            SymbolResolution::Symbol(_)
                            | SymbolResolution::Builtin
                            | SymbolResolution::Unbound => {}
                        },
                    }
                }
                GoBindings {
                    scope,
                    anchors: plan.anchors,
                }
            })
        })
    }
}

/// Bound zero-allocation preorder traversal session over `TsGoTreeService` using `tree_sitter::TreeCursor`.
pub(crate) struct TsGoPreorderWalkService<'a, T, V> {
    /// Borrowed `tree-sitter-go` syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsGoPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, F, S, V> PreorderWalkServicePort
    for TsGoPreorderWalkService<'_, TsGoTreeService<'ast, I, F, S>, V>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    V: PreorderVisitorServicePort<GoNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let root_bits = self.tree.kind_bits_of(root.inner);
        let root_leave = match self.visitor.interest(root_bits) {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => FrameLeave::None,
            NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                if self.visitor.enter(root, self.tree.facts_of(root))? != WalkDecision::Descend {
                    return Ok(());
                }
                FrameLeave::Leave(root)
            }
        };

        let tables = self.tree.tables;
        let comment_id = tables.comment_kind_id.0;
        let mut cursor = root.inner.walk();
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        stack.push(root_leave);
        let mut step = WalkStep::Descend;

        loop {
            match children::advance_cursor(&mut cursor, &mut step) {
                CursorStep::AtNode => {}
                CursorStep::LeaveParent => {
                    if let Some(FrameLeave::Leave(leaving)) = stack.pop() {
                        self.visitor.leave(leaving);
                    }
                    if stack.is_empty() {
                        return Ok(());
                    }
                    continue;
                }
                CursorStep::Done => return Ok(()),
            }
            let ts_node = cursor.node();
            let raw_id = ts_node.kind_id();
            if !ts_node.is_named() || raw_id == comment_id {
                step = WalkStep::Advance;
                continue;
            }
            let kind_idx = usize::from(raw_id);
            let Some(&MappedNode::Known(node_kind)) = tables.node_by_id.get(kind_idx) else {
                step = WalkStep::Advance;
                continue;
            };
            let bits = syntax_types::kind_bits(Kind::Node(node_kind));
            let leaf = match tables.leaf_by_id.get(kind_idx) {
                Some(&flag) => flag,
                None => Flag::Lowered,
            };
            let interest = self.visitor.interest(bits);

            if interest == NodeInterest::SkipSubtree
                || (leaf == Flag::Raised
                    && matches!(
                        interest,
                        NodeInterest::DescendOnly | NodeInterest::AncestorsOnly
                    ))
            {
                step = WalkStep::Advance;
                continue;
            }
            if interest == NodeInterest::DescendOnly {
                stack.push(FrameLeave::None);
                step = WalkStep::Descend;
                continue;
            }

            let field = cursor.field_id().map_or(FieldCode::NO_FIELD, |fid| {
                tables
                    .field_by_ts_id
                    .get(NonZeroUsize::from(fid).get())
                    .copied()
                    .unwrap_or(FieldCode::NO_FIELD)
            });
            let go_node = GoNode {
                inner: ts_node,
                field,
            };
            let facts = NodeFacts {
                kind: bits,
                field,
                tag: tokens::operator_tag(ts_node, self.tree.bom, tables),
                span: schemas::node_span(ts_node, self.tree.bom),
            };
            if leaf == Flag::Raised {
                self.visitor.visit_leaf(go_node, facts)?;
                step = WalkStep::Advance;
            } else if self.visitor.enter(go_node, facts)? == WalkDecision::Descend {
                stack.push(FrameLeave::Leave(go_node));
                step = WalkStep::Descend;
            } else {
                step = WalkStep::Advance;
            }
        }
    }
}

impl<'ast, I, F, S> SyntaxTreeServicePort for TsGoTreeService<'ast, I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Node = GoNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TsGoPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        GoNode {
            inner: self.root,
            field: FieldCode::NO_FIELD,
        }
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.facts_of(node)
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        match self.tables.leaf_by_id.get(usize::from(node.inner.kind_id())) {
            Some(&flag) => flag,
            None => Flag::Lowered,
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        children::sibling_edges(node, self.tables)
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        tokens::operator_of(node.inner, self.bom, self.tables)
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        children::push_children(node, self.tables, out);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        children::push_field_children(node, field, self.tables, out);
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        children::find_field_child(node, field, self.tables)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        tokens::direct_tokens(
            node.inner,
            self.source,
            self.bom,
            self.tables,
            selection,
            out,
        );
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        match property {
            SyntaxProperty::StaticName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::ExpressionPure => {
                Ok(
                    literals::node_local_fact(node.inner, self.source, self.tables, property)
                        .unwrap_or(SyntaxValue::Absent),
                )
            }
            SyntaxProperty::QualifiedName => {
                let kind = self.tables.node_by_id.get(usize::from(node.inner.kind_id()));
                if !matches!(
                    kind,
                    Some(&MappedNode::Known(
                        Node::SelectorExpression | Node::QualifiedType
                    ))
                ) {
                    return Ok(SyntaxValue::Absent);
                }
                let table = self.qualified.get_or_init(|| {
                    self.instruments.measure(TsGoPoint::Qualified.into(), || {
                        qualified::collect_qualified_names(
                            self.root,
                            self.source,
                            self.bom,
                            self.tables,
                        )
                    })
                });
                let span = SpanKey::from(schemas::node_span(node.inner, self.bom));
                Ok(table
                    .by_span
                    .get(&span)
                    .map_or(SyntaxValue::Absent, |text| {
                        SyntaxValue::Text(text.0.as_ref().into())
                    }))
            }
            SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::ScopeId => Ok(self
                .ensure_bindings()
                .scope
                .query(schemas::node_span(node.inner, self.bom), property)),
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
        let owner_span = schemas::node_span(owner.inner, self.bom);
        if token.span.start < owner_span.start || token.span.end > owner_span.end {
            return Ok(SyntaxValue::Absent);
        }
        if property == SyntaxProperty::StaticName {
            let shift = usize::try_from(u32::from(self.bom)).unwrap_or(0);
            let start = usize::try_from(u32::from(token.span.start))
                .unwrap_or(0)
                .saturating_sub(shift);
            let end = usize::try_from(u32::from(token.span.end))
                .unwrap_or(0)
                .saturating_sub(shift);
            Ok(self
                .source
                .0
                .get(start..end)
                .map_or(SyntaxValue::Absent, |text| SyntaxValue::Text(text.into())))
        } else {
            Err(WalkError::Unsupported)
        }
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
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
            self.instruments.measure(TsGoPoint::Comments.into(), || {
                tokens::collect_comments(self.root, self.source, self.bom, self.tables)
            })
        })
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        match entry.field {
            FieldCode(_) => Err(WalkError::Unsupported),
        }
    }

    #[inline]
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
        let table = self.ensure_bindings();
        let AnchorSpan::Found(target_span) = table.scope.semantic_anchor(SemanticAnchorQuery {
            span: schemas::node_span(node.inner, self.bom),
            edge,
        }) else {
            return NodeLookup::Absent;
        };
        let Some(&target) = table.anchors.get(&target_span) else {
            return NodeLookup::Absent;
        };
        if track_ancestors == Flag::Raised {
            bindings::push_ancestors(target.inner, self.tables, ancestors);
        }
        NodeLookup::Found(target)
    }
}
