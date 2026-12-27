//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `tree-sitter-elixir`.

use super::passes::bindings::ScopeBuilderServicePort;
use super::passes::{bindings, facts, qualified, tokens};
use super::schemas;
use super::types::{
    CommentScratch, ExBindings, ExFactMiss, ExGrammarTables, ExNode, ExQualifiedText, ExRootNodeId,
    ExSourceText, ExSpanKey, ExTreeInput, ExTreeStorage,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell, RefMut};
use rustc_hash::FxHashMap;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort as _;
use ryo_language::walk::concepts::lexical_scope::schema::{AnchorSpan, SemanticAnchorQuery};
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FactBytesMatch, FieldChild, KindMask, NodeFacts, NodeInterest,
    NodeLookup, NodeOperator, SemanticEdge, SiblingEdges, SyntaxToken, TokenKindMasks,
    TokenSelection, WalkDecision,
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
use std::borrow::Cow;
use std::sync::Arc;
use tree_sitter::{Language, Tree, TreeCursor};

/// Exclusive measurement points owned by `ts_tree`.
enum ExTreePoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one Elixir file via `tree-sitter-elixir`.
    Parse,
    /// Lazily materialize file comments on demand.
    Comments,
    /// Lazily resolve alias-aware qualified names for the file.
    Qualified,
    /// Lazily build Elixir lexical scopes and bindings for the file.
    Bindings,
}

impl From<ExTreePoint> for PointName {
    fn from(point: ExTreePoint) -> Self {
        match point {
            ExTreePoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            ExTreePoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            ExTreePoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            ExTreePoint::Qualified => {
                concat!(module_path!(), stringify!(.), stringify!(qualified)).into()
            }
            ExTreePoint::Bindings => {
                concat!(module_path!(), stringify!(.), stringify!(bindings)).into()
            }
        }
    }
}

/// Local tree-reader selection wired by the adapter factory.
pub(super) trait ExTreeSession<I, G, F> {
    /// Borrowed read-only syntax-tree view for one parsed Elixir file.
    type Tree<'ast, 'a>: SyntaxTreeServicePort + From<ExTreeInput<'ast, 'a, I, G, F>>
    where
        'ast: 'a,
        I: 'a,
        G: 'a,
        F: 'a;
}

/// Zero-shadow-tree Elixir syntax-tree adapter backed by `tree-sitter-elixir`.
#[derive(Clone)]
pub(super) struct SyntaxTreeTsTreeAdapter<I, G, F> {
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// Field-code encoder injected by the provider.
    nodes: G,
    /// Preloaded `tree-sitter-elixir` language grammar handle.
    language: Language,
    /// Precomputed O(1) kind and field translation tables shared across clones.
    tables: Arc<ExGrammarTables>,
    /// Shared zero-sized factory producing per-file `LexicalScopeServicePort` instances.
    scope_factory: F,
}

impl<I, G, F> SyntaxTreeTsTreeAdapter<I, G, F>
where
    I: Instruments,
{
    /// Bind the adapter to instruments, field-code service, and scope factory.
    pub(super) fn new(instruments: I, nodes: G, scope_factory: F) -> Self {
        let language = Language::new(tree_sitter_elixir::LANGUAGE);
        let tables = Arc::new(schemas::build_tables(&language));
        Self {
            instruments,
            nodes,
            language,
            tables,
            scope_factory,
        }
    }
}

impl<I, G, F> SyntaxTreeOutboundPort for SyntaxTreeTsTreeAdapter<I, G, F>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: ScopeBuilderServicePort<I>,
{
    type Storage = ExTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ExTreeSessionService<'a, I, G, F, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(ExTreePoint::Storage.into(), schemas::new_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        String::from("elixir:ts_tree")
    }
}

/// Bound per-worker session lending one borrowed `ExTreeReader` per Elixir file.
pub(super) struct ExTreeSessionService<'a, I, G, F, C> {
    /// Owning adapter with tables and instruments.
    adapter: &'a SyntaxTreeTsTreeAdapter<I, G, F>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable `tree-sitter::Parser` storage.
    storage: &'a mut ExTreeStorage,
}

impl<'a, I, G, F, C>
    From<(
        &'a SyntaxTreeTsTreeAdapter<I, G, F>,
        &'a mut C,
        &'a mut ExTreeStorage,
    )> for ExTreeSessionService<'a, I, G, F, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeTsTreeAdapter<I, G, F>,
            &'a mut C,
            &'a mut ExTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

/// Read-only pure language-fact view over one borrowed `tree_sitter::Tree`.
pub(super) struct ExTreeReader<'ast, 'a, I, G, F>
where
    F: ScopeBuilderServicePort<I>,
{
    /// Borrowed `tree-sitter` syntax tree.
    tree: &'ast Tree,
    /// O(1) root node id for span clamping without `TsNode::parent()` walks.
    root_id: ExRootNodeId,
    /// Validated UTF-8 source text.
    source: ExSourceText<'ast>,
    /// Source byte length for root span.
    source_len: Offset,
    /// Precomputed O(1) grammar tables.
    tables: &'a ExGrammarTables,
    /// Field-code encoder.
    nodes: &'a G,
    /// Exclusive measurement kit.
    instruments: &'a I,
    /// Shared lexical scope service factory.
    scope_factory: &'a F,
    /// Lazily initialized reusable per-file `TreeCursor` avoiding per-call C-heap allocations.
    cursor: OnceCell<RefCell<TreeCursor<'ast>>>,
    /// Lazy exact bitset of lexical token kinds present in `tree`.
    token_kinds: OnceCell<KindMask>,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized `#` comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily resolved alias-aware qualified names keyed by `ExSpanKey`.
    qualified: OnceCell<FxHashMap<ExSpanKey, ExQualifiedText>>,
    /// Lazily built Elixir lexical scope and binding table with O(1) anchors.
    bindings: OnceCell<ExBindings<'ast, F::Scope>>,
}

impl<'ast, 'a, I, G, F> From<ExTreeInput<'ast, 'a, I, G, F>> for ExTreeReader<'ast, 'a, I, G, F>
where
    F: ScopeBuilderServicePort<I>,
{
    fn from(input: ExTreeInput<'ast, 'a, I, G, F>) -> Self {
        Self {
            tree: input.tree,
            root_id: ExRootNodeId(input.tree.root_node().id()),
            source: input.source,
            source_len: input.source_len,
            tables: input.tables,
            nodes: input.nodes,
            instruments: input.instruments,
            scope_factory: input.scope_factory,
            cursor: OnceCell::new(),
            token_kinds: OnceCell::new(),
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings: OnceCell::new(),
        }
    }
}

impl<'ast, I, G, F> ExTreeReader<'ast, '_, I, G, F>
where
    I: Instruments,
    F: ScopeBuilderServicePort<I>,
{
    /// Borrow the lazily initialized reusable per-file `TreeCursor`.
    #[inline]
    fn borrow_cursor(&self) -> RefMut<'_, TreeCursor<'ast>> {
        self.cursor
            .get_or_init(|| RefCell::new(self.tree.root_node().walk()))
            .borrow_mut()
    }

    /// Lazily build or borrow the shared lexical scope service and O(1) declaration anchors.
    fn ensure_bindings(&self) -> &ExBindings<'ast, F::Scope> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(ExTreePoint::Bindings.into(), || {
                let root_span =
                    schemas::node_span(self.tree.root_node(), self.root_id, self.source_len);
                let scope = self
                    .scope_factory
                    .create(self.instruments.clone(), root_span);
                bindings::collect_bindings(
                    scope,
                    self.tree,
                    self.source,
                    self.source_len,
                    self.tables,
                )
            })
        })
    }
}

/// Preorder traversal frame for `ExPreorderWalkService`.
enum ExWalkFrame<'ast> {
    /// Enter or visit `ExNode`.
    Enter(ExNode<'ast>),
    /// Leave `ExNode` after all descendants finish.
    Leave(ExNode<'ast>),
}

/// Bound preorder traversal session pairing an `ExTreeReader` with one engine visitor.
pub(crate) struct ExPreorderWalkService<'a, T, V> {
    /// Borrowed Elixir syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for ExPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, G, F, V> PreorderWalkServicePort
    for ExPreorderWalkService<'_, ExTreeReader<'ast, '_, I, G, F>, V>
where
    I: Instruments,
    G: NodeServicePort,
    F: ScopeBuilderServicePort<I>,
    V: PreorderVisitorServicePort<ExNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let mut cursor = root.raw.walk();
        let mut stack = Vec::with_capacity(64_usize);
        let mut kids = Vec::with_capacity(16_usize);
        stack.push(ExWalkFrame::Enter(root));
        while let Some(frame) = stack.pop() {
            match frame {
                ExWalkFrame::Leave(node) => self.visitor.leave(node),
                ExWalkFrame::Enter(node) => {
                    let kind = self.tree.node_kind(node);
                    let leaf = self.tree.is_leaf(node);
                    let descend = match self.visitor.interest(kind) {
                        NodeInterest::SkipSubtree => Flag::Lowered,
                        NodeInterest::DescendOnly => {
                            if leaf == Flag::Lowered {
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                        NodeInterest::AncestorsOnly if leaf == Flag::Raised => Flag::Lowered,
                        NodeInterest::AncestorsOnly => {
                            if self.visitor.enter_ancestor(node, kind)? == WalkDecision::Descend {
                                stack.push(ExWalkFrame::Leave(node));
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                        NodeInterest::Visit if leaf == Flag::Raised => {
                            self.visitor.visit_leaf(node, self.tree.node(node))?;
                            Flag::Lowered
                        }
                        NodeInterest::Visit => {
                            if self.visitor.enter(node, self.tree.node(node))?
                                == WalkDecision::Descend
                            {
                                stack.push(ExWalkFrame::Leave(node));
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.clear();
                        schemas::ExChildCollector::new(self.tree.tables, &mut cursor)
                            .push_ast_children(node, &mut kids);
                        stack.extend(kids.iter().rev().copied().map(ExWalkFrame::Enter));
                    }
                }
            }
        }
        Ok(())
    }
}

impl<'ast, I, G, F> SyntaxTreeServicePort for ExTreeReader<'ast, '_, I, G, F>
where
    I: Instruments,
    G: NodeServicePort,
    F: ScopeBuilderServicePort<I>,
{
    type Node = ExNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = ExPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        let root_field = self.nodes.field_code(Field::None);
        ExNode {
            raw: self.tree.root_node(),
            field_code: root_field,
            edges: SiblingEdges::Neither,
        }
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: self.tables.kind_bits(node.raw.kind_id()),
            field: node.field_code,
            tag: schemas::operator_tag(node.raw, self.tables),
            span: schemas::node_span(node.raw, self.root_id, self.source_len),
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        self.tables.is_leaf(node.raw.kind_id())
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        node.edges
    }

    fn operator(&self, node: Self::Node) -> NodeOperator {
        schemas::node_operator(node.raw, self.tables)
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let mut cursor = self.borrow_cursor();
        schemas::ExChildCollector::new(self.tables, &mut cursor).push_ast_children(node, out);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if self.tables.is_leaf(node.raw.kind_id()) == Flag::Raised {
            return;
        }
        let target_ts_id = self.tables.ts_field_id(field);
        if target_ts_id == 0_u16 {
            return;
        }
        let mut cursor = self.borrow_cursor();
        cursor.reset(node.raw);
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                if self.tables.is_ast(child.kind_id()) == Flag::Raised
                    && cursor
                        .field_id()
                        .is_some_and(|raw_id| raw_id.get() == target_ts_id)
                {
                    out.push(ExNode {
                        raw: child,
                        field_code: field,
                        edges: SiblingEdges::Both,
                    });
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        if self.tables.is_leaf(node.raw.kind_id()) == Flag::Raised {
            return FieldChild::Absent;
        }
        let target_ts_id = self.tables.ts_field_id(field);
        if target_ts_id == 0_u16 {
            return FieldChild::Absent;
        }
        let mut found = FieldChild::Absent;
        let mut cursor = self.borrow_cursor();
        cursor.reset(node.raw);
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                if self.tables.is_ast(child.kind_id()) == Flag::Raised
                    && cursor
                        .field_id()
                        .is_some_and(|raw_id| raw_id.get() == target_ts_id)
                {
                    let ex_child = ExNode {
                        raw: child,
                        field_code: field,
                        edges: SiblingEdges::Both,
                    };
                    match found {
                        FieldChild::Absent => found = FieldChild::Single(ex_child),
                        FieldChild::Single(_) | FieldChild::Multiple => {
                            return FieldChild::Multiple;
                        }
                    }
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        found
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        tokens::push_node_tokens(node.raw, self.tables, selection, out);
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
                match facts::static_name_cow(node.raw, self.source, self.tables) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(ExFactMiss::Inapplicable | ExFactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::StringRaw {
            return Ok(match facts::string_raw_str(node.raw, self.source) {
                Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                Err(ExFactMiss::Inapplicable | ExFactMiss::Overflow) => FactBytesMatch::Absent,
            });
        }
        if property == SyntaxProperty::NumericDigits {
            return Ok(match facts::numeric_digits_str(node.raw, self.source) {
                Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                Err(ExFactMiss::Inapplicable | ExFactMiss::Overflow) => FactBytesMatch::Absent,
            });
        }
        if property == SyntaxProperty::QualifiedName {
            if !matches!(node.raw.kind(), "alias" | "dot" | "call" | "identifier") {
                return Ok(FactBytesMatch::Absent);
            }
            let span = schemas::node_span(node.raw, self.root_id, self.source_len);
            let table = self.qualified.get_or_init(|| {
                self.instruments.measure(ExTreePoint::Qualified.into(), || {
                    qualified::collect_qualified_names(
                        self.tree,
                        self.source,
                        self.source_len,
                        self.tables,
                    )
                })
            });
            return Ok(table
                .get(&ExSpanKey::from(span))
                .map_or(FactBytesMatch::Absent, |name| {
                    FactBytesMatch::Found(inspect(name.0.as_bytes()))
                }));
        }
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            Ok(FactBytesMatch::Found(inspect(text.as_bytes())))
        } else {
            Ok(FactBytesMatch::Absent)
        }
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        let span = schemas::node_span(node.raw, self.root_id, self.source_len);
        if property == SyntaxProperty::QualifiedName {
            if !matches!(node.raw.kind(), "alias" | "dot" | "call" | "identifier") {
                return Ok(SyntaxValue::Absent);
            }
            let table = self.qualified.get_or_init(|| {
                self.instruments.measure(ExTreePoint::Qualified.into(), || {
                    qualified::collect_qualified_names(
                        self.tree,
                        self.source,
                        self.source_len,
                        self.tables,
                    )
                })
            });
            return Ok(table
                .get(&ExSpanKey::from(span))
                .map_or(SyntaxValue::Absent, |name| {
                    SyntaxValue::Text(name.0.as_ref().into())
                }));
        }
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
            return Ok(self.ensure_bindings().scope.query(span, property));
        }
        facts::node_fact(node.raw, self.source, self.tables, property)
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        if schemas::node_span(owner.raw, self.root_id, self.source_len) == token.span {
            return self.fact(owner, property);
        }
        Ok(SyntaxValue::Absent)
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        if !self.tree.root_node().has_error() {
            out.reserve(0_usize);
        }
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.tables.kind_bits(node.raw.kind_id())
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

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        let mask = self
            .token_kinds
            .get_or_init(|| tokens::collect_token_kinds(self.tree, self.tables));
        mask[kind]
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            let mut slot = self.comments_scratch.borrow_mut();
            match core::mem::replace(&mut *slot, CommentScratch::Taken) {
                CommentScratch::Available(buf) => {
                    self.instruments.measure(ExTreePoint::Comments.into(), || {
                        schemas::collect_comments_into(self.tree, self.source, buf);
                    });
                    schemas::freeze_comments(buf)
                }
                CommentScratch::Taken => &[],
            }
        })
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let table = self.ensure_bindings();
        let AnchorSpan::Found(target_span) = table.scope.semantic_anchor(SemanticAnchorQuery {
            span: schemas::node_span(node.raw, self.root_id, self.source_len),
            edge,
        }) else {
            return NodeLookup::Absent;
        };
        let Some(&target_raw) = table.anchors.get(&target_span) else {
            return NodeLookup::Absent;
        };
        let edges = if target_raw.id() == self.root_id.0 {
            SiblingEdges::Neither
        } else {
            SiblingEdges::Both
        };
        NodeLookup::Found(ExNode {
            raw: target_raw,
            field_code: bindings::resolve_field_code(
                self.tree.root_node(),
                target_raw,
                self.tables,
            ),
            edges,
        })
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
        bindings::push_ancestors(self.tree.root_node(), target.raw, self.tables, ancestors);
        NodeLookup::Found(target)
    }

    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let ExNode { .. } = entry;
        Err(WalkError::Unsupported)
    }
}

impl<I, G, F, C> SyntaxTreeSessionServicePort for ExTreeSessionService<'_, I, G, F, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: ScopeBuilderServicePort<I>,
    C: TreeConsumerServicePort,
    Self: ExTreeSession<I, G, F>,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0_u8) {
            return Err(WalkError::Library);
        }
        let bytes = <&[u8]>::from(source);
        let Ok(len) = u32::try_from(bytes.len()) else {
            return Err(WalkError::Library);
        };
        let source_len = Offset::from(len);
        let text = schemas::readable(source);
        let utf8_valid = if matches!(text, Cow::Borrowed(_)) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let kit = &self.adapter.instruments;
        let parsed = {
            let parser = schemas::ensure_parser(self.storage, &self.adapter.language)?;
            kit.measure(ExTreePoint::Parse.into(), || {
                parser.parse(text.as_ref(), None)
            })
        };
        let Some(tree) = parsed else {
            schemas::reset_storage(self.storage, bytes.len());
            return Err(WalkError::Library);
        };
        schemas::collect_syntax_errors(&tree, &mut self.storage.diagnostics);
        for span in &self.storage.diagnostics {
            self.consumer.syntax_diagnostic(*span);
        }
        if utf8_valid == Flag::Lowered || !self.storage.diagnostics.is_empty() {
            drop(tree);
            schemas::reset_storage(self.storage, bytes.len());
            return Ok(SyntaxAcceptance::Rejected);
        }
        let walk_result = {
            let view = <Self as ExTreeSession<I, G, F>>::Tree::from(ExTreeInput {
                tree: &tree,
                source: ExSourceText(text.as_ref()),
                source_len,
                tables: self.adapter.tables.as_ref(),
                nodes: &self.adapter.nodes,
                instruments: kit,
                scope_factory: &self.adapter.scope_factory,
                comments: &mut self.storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        drop(tree);
        schemas::reset_storage(self.storage, bytes.len());
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}
