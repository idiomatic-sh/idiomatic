//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `tree-sitter-haskell`.

mod session;
mod walk;

pub(crate) use self::walk::TsPreorderWalkService;
use super::passes::{bindings, facts, qualified, tokens};
use super::schemas;
use super::types::{
    AstChildSink, CommentScratch, FactMiss, GrammarTables, HsBindings, HsNode, QualifiedText,
    RootNodeId, ScopeAction, SourceText, SpanKey, TsParseView, TsTreeInput, TsTreeStorage,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{HaskellEdition, Settings};
use core::cell::{OnceCell, RefCell, RefMut};
use core::marker::PhantomData;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, RefSpec, SemanticAnchorQuery,
    SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FactBytesMatch, FieldChild, KindMask, NodeFacts, NodeLookup,
    NodeOperator, SemanticEdge, SiblingEdges, SyntaxToken, TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree::service::{
    collect_file_tokens, collect_span_tokens,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, PointName, SyntaxProperty,
};
use std::sync::Arc;
use tree_sitter::{Language, Tree, TreeCursor};

/// Exclusive measurement points owned by `ts_tree`.
enum TreePoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one Haskell file via `tree-sitter-haskell`.
    Parse,
    /// Lazily materialize file comments and pragmas on demand.
    Comments,
    /// Lazily resolve import-aware qualified names for the file.
    Qualified,
    /// Lazily build Haskell lexical scopes and bindings for the file.
    Bindings,
}

impl From<TreePoint> for PointName {
    fn from(point: TreePoint) -> Self {
        match point {
            TreePoint::Storage => {
                concat!(module_path!(), stringify!(.), stringify!(storage)).into()
            }
            TreePoint::Parse => concat!(module_path!(), stringify!(.), stringify!(parse)).into(),
            TreePoint::Comments => {
                concat!(module_path!(), stringify!(.), stringify!(comments)).into()
            }
            TreePoint::Qualified => {
                concat!(module_path!(), stringify!(.), stringify!(qualified)).into()
            }
            TreePoint::Bindings => {
                concat!(module_path!(), stringify!(.), stringify!(bindings)).into()
            }
        }
    }
}

/// Local read-only syntax-tree view factory bound to one Haskell adapter.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax-tree view for one parsed Haskell file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Construct a borrowed read-only syntax-tree view over one parsed Haskell tree.
    fn view<'ast>(&'ast self, parsed: TsParseView<'ast>) -> Self::View<'ast>;
}

/// Zero-shadow-tree Haskell syntax-tree adapter backed by `tree-sitter-haskell`.
pub(super) struct SyntaxTreeTsTreeAdapter<I, G, F, S> {
    /// Configured Haskell language settings.
    settings: Settings,
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// Field-code encoder injected by the provider.
    nodes: G,
    /// Preloaded `tree-sitter-haskell` language grammar handle.
    language: Language,
    /// Precomputed O(1) kind and field translation tables shared across clones.
    tables: Arc<GrammarTables>,
    /// Shared zero-sized factory producing per-file `LexicalScopeServicePort` instances.
    scope_factory: F,
    /// Marker tying the concrete `LexicalScopeServicePort` type.
    scope_marker: PhantomData<fn() -> S>,
}

impl<I: Clone, G: Clone, F: Clone, S> Clone for SyntaxTreeTsTreeAdapter<I, G, F, S> {
    fn clone(&self) -> Self {
        Self {
            settings: self.settings,
            instruments: self.instruments.clone(),
            nodes: self.nodes.clone(),
            language: self.language.clone(),
            tables: Arc::clone(&self.tables),
            scope_factory: self.scope_factory.clone(),
            scope_marker: PhantomData,
        }
    }
}

impl<I, G, F, S> SyntaxTreeTsTreeAdapter<I, G, F, S>
where
    I: Instruments,
{
    /// Bind the adapter to Haskell settings, instruments, field-code service, and scope factory.
    pub(super) fn new(settings: Settings, instruments: I, nodes: G, scope_factory: F) -> Self {
        let language = Language::new(tree_sitter_haskell::LANGUAGE);
        let tables = Arc::new(schemas::build_tables(&language));
        Self {
            settings,
            instruments,
            nodes,
            language,
            tables,
            scope_factory,
            scope_marker: PhantomData,
        }
    }
}

impl<I, G, F, S> SyntaxTreeOutboundPort for SyntaxTreeTsTreeAdapter<I, G, F, S>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Storage = TsTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TsTreeSessionService<'a, I, G, F, S, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TreePoint::Storage.into(), schemas::new_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        match self.settings.edition() {
            HaskellEdition::Haskell98 => String::from("haskell:ts_tree:edition=Haskell98"),
            HaskellEdition::Haskell2010 => String::from("haskell:ts_tree:edition=Haskell2010"),
            HaskellEdition::Ghc2021 => String::from("haskell:ts_tree:edition=Ghc2021"),
            HaskellEdition::Ghc2024 => String::from("haskell:ts_tree:edition=Ghc2024"),
        }
    }
}

/// Bound per-worker session lending one borrowed `TsTreeReader` per Haskell file.
pub(super) struct TsTreeSessionService<'a, I, G, F, S, C> {
    /// Owning adapter with settings, tables, and instruments.
    adapter: &'a SyntaxTreeTsTreeAdapter<I, G, F, S>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable `tree-sitter::Parser` storage.
    storage: &'a mut TsTreeStorage,
}

impl<I, G, F, S> SyntaxTreeViewServicePort for SyntaxTreeTsTreeAdapter<I, G, F, S>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type View<'ast>
        = TsTreeReader<'ast, I, G, F, S>
    where
        Self: 'ast;

    #[inline]
    fn view<'ast>(&'ast self, parsed: TsParseView<'ast>) -> Self::View<'ast> {
        Self::View::from(TsTreeInput {
            tree: parsed.tree,
            source: parsed.source,
            source_len: parsed.source_len,
            tables: self.tables.as_ref(),
            nodes: &self.nodes,
            instruments: &self.instruments,
            scope_factory: &self.scope_factory,
            comments: parsed.comments,
            scope_marker: PhantomData,
        })
    }
}

impl<'a, I, G, F, S, C>
    From<(
        &'a SyntaxTreeTsTreeAdapter<I, G, F, S>,
        &'a mut C,
        &'a mut TsTreeStorage,
    )> for TsTreeSessionService<'a, I, G, F, S, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeTsTreeAdapter<I, G, F, S>,
            &'a mut C,
            &'a mut TsTreeStorage,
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
pub(super) struct TsTreeReader<'ast, I, G, F, S>
where
    S: LexicalScopeServicePort,
{
    /// Borrowed `tree-sitter` syntax tree.
    tree: &'ast Tree,
    /// O(1) root node id for span clamping without `TsNode::parent()` walks.
    root_id: RootNodeId,
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length for root span.
    source_len: Offset,
    /// Precomputed O(1) grammar tables.
    tables: &'ast GrammarTables,
    /// Field-code encoder.
    nodes: &'ast G,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Shared lexical scope service factory closure.
    scope_factory: &'ast F,
    /// Lazily initialized reusable per-file `TreeCursor` avoiding per-call C-heap allocations.
    cursor: OnceCell<RefCell<TreeCursor<'ast>>>,
    /// Lazy exact bitset of lexical token kinds present in `tree`.
    token_kinds: OnceCell<KindMask>,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized comments, haddock, and pragmas frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily resolved import-aware qualified names keyed by `SpanKey`.
    qualified: OnceCell<FxHashMap<SpanKey, QualifiedText>>,
    /// Lazily built Haskell lexical scope and binding table with O(1) anchors.
    bindings: OnceCell<HsBindings<'ast, S>>,
}

impl<'ast, I, G, F, S> From<TsTreeInput<'ast, I, G, F, S>> for TsTreeReader<'ast, I, G, F, S>
where
    S: LexicalScopeServicePort,
{
    fn from(input: TsTreeInput<'ast, I, G, F, S>) -> Self {
        Self {
            tree: input.tree,
            root_id: RootNodeId(input.tree.root_node().id()),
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

impl<'ast, I, G, F, S> TsTreeReader<'ast, I, G, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    /// Borrow the lazily initialized reusable per-file `TreeCursor`.
    #[inline]
    fn borrow_cursor(&self) -> RefMut<'_, TreeCursor<'ast>> {
        self.cursor
            .get_or_init(|| RefCell::new(self.tree.root_node().walk()))
            .borrow_mut()
    }

    /// Borrow precomputed grammar lookup tables for sibling-aware preorder walking.
    #[inline]
    pub(super) const fn tables(&self) -> &'ast GrammarTables {
        self.tables
    }

    /// Lazily build or borrow the import-aware qualified name lookup table.
    fn ensure_qualified(&self) -> &FxHashMap<SpanKey, QualifiedText> {
        self.qualified.get_or_init(|| {
            self.instruments.measure(TreePoint::Qualified.into(), || {
                qualified::collect_qualified_names(self.tree, self.source, self.tables)
            })
        })
    }

    /// Lazily build or borrow the shared lexical scope service and O(1) declaration anchors.
    fn ensure_bindings(&self) -> &HsBindings<'ast, S> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(TreePoint::Bindings.into(), || {
                let root_span =
                    schemas::node_span(self.tree.root_node(), self.root_id, self.source_len);
                let mut scope = (self.scope_factory)(self.instruments.clone(), root_span);
                let actions = bindings::collect_binding_actions(
                    self.tree,
                    self.source,
                    self.source_len,
                    self.tables,
                );
                let mut anchors = FxHashMap::with_hasher(FxBuildHasher);
                for action in actions {
                    match action {
                        ScopeAction::PushScope(span) => {
                            let prev = scope.current_scope();
                            let pushed = scope.push_scope(span);
                            debug_assert!(pushed != prev, "pushed scope must differ from parent");
                        }
                        ScopeAction::PopScope => {
                            let prev = scope.current_scope();
                            let restored = scope.pop_scope();
                            debug_assert!(
                                restored != prev || prev == LexicalScopeId(0_usize),
                                "popped scope must restore parent",
                            );
                        }
                        ScopeAction::RecordNodeScope(span) => {
                            scope.record_node_scope(span);
                        }
                        ScopeAction::Declare {
                            name,
                            category,
                            decl_span,
                            node_span,
                            anchor,
                        } => {
                            scope.record_node_scope(decl_span);
                            if let DeclOutcome::Primary(_) = scope.declare(DeclSpec {
                                namespace: bindings::HS_NAMESPACE,
                                name: NameText::from(name),
                                kind: NameText::from(category),
                                decl_span,
                                node_span,
                                placement: DeclPlacement::CurrentScope,
                            }) {
                                anchors.extend([(node_span, anchor)]);
                            }
                        }
                        ScopeAction::ReadIfUndeclared {
                            name,
                            span,
                            builtin,
                        } => {
                            if scope.semantic_anchor(SemanticAnchorQuery {
                                span,
                                edge: SemanticEdge::Declaration,
                            }) == AnchorSpan::Absent
                            {
                                scope.record_node_scope(span);
                                match scope.record_ref(RefSpec {
                                    namespace: bindings::HS_NAMESPACE,
                                    name: NameText::from(name),
                                    span,
                                    access: BindingAccess::Read,
                                    builtin,
                                }) {
                                    SymbolResolution::Symbol(_)
                                    | SymbolResolution::Builtin
                                    | SymbolResolution::Unbound => {}
                                }
                            }
                        }
                    }
                }
                HsBindings { scope, anchors }
            })
        })
    }
}

impl<'ast, I, G, F, S> SyntaxTreeServicePort for TsTreeReader<'ast, I, G, F, S>
where
    I: Instruments,
    G: NodeServicePort,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    type Node = HsNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TsPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        let root_field = self.nodes.field_code(Field::None);
        HsNode {
            raw: self.tree.root_node(),
            field_code: root_field,
            edges: SiblingEdges::Neither,
        }
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: schemas::kind_bits(self.tables, node.raw.kind_id()),
            field: node.field_code,
            tag: schemas::operator_tag(node.raw, self.tables),
            span: schemas::node_span(node.raw, self.root_id, self.source_len),
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::is_leaf(self.tables, node.raw.kind_id())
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
        let mut sink = AstChildSink {
            cursor: &mut cursor,
            out,
        };
        schemas::push_ast_children(node, self.tables, &mut sink);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if schemas::is_leaf(self.tables, node.raw.kind_id()) == Flag::Raised {
            return;
        }
        let target_ts_id = schemas::ts_field_id(self.tables, field);
        if target_ts_id == 0_u16 {
            return;
        }
        let mut cursor = self.borrow_cursor();
        cursor.reset(node.raw);
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised
                    && cursor
                        .field_id()
                        .is_some_and(|raw_id| raw_id.get() == target_ts_id)
                {
                    out.push(HsNode {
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
        if schemas::is_leaf(self.tables, node.raw.kind_id()) == Flag::Raised {
            return FieldChild::Absent;
        }
        let target_ts_id = schemas::ts_field_id(self.tables, field);
        if target_ts_id == 0_u16 {
            return FieldChild::Absent;
        }
        let mut found = FieldChild::Absent;
        let mut cursor = self.borrow_cursor();
        cursor.reset(node.raw);
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised
                    && cursor
                        .field_id()
                        .is_some_and(|raw_id| raw_id.get() == target_ts_id)
                {
                    let hs_child = HsNode {
                        raw: child,
                        field_code: field,
                        edges: SiblingEdges::Both,
                    };
                    match found {
                        FieldChild::Absent => found = FieldChild::Single(hs_child),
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
                match facts::static_name_str(node.raw, self.source, self.tables) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::StringRaw {
            return Ok(match facts::string_raw_str(node.raw, self.source) {
                Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
            });
        }
        if property == SyntaxProperty::NumericDigits {
            return Ok(match facts::numeric_digits_str(node.raw, self.source) {
                Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
            });
        }
        if property == SyntaxProperty::QualifiedName {
            if !matches!(
                node.raw.kind(),
                "variable" | "constructor" | "operator" | "constructor_operator" | "qualified"
            ) {
                return Ok(FactBytesMatch::Absent);
            }
            let span = schemas::node_span(node.raw, self.root_id, self.source_len);
            return Ok(self
                .ensure_qualified()
                .get(&SpanKey::from(span))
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
            if !matches!(
                node.raw.kind(),
                "variable" | "constructor" | "operator" | "constructor_operator" | "qualified"
            ) {
                return Ok(SyntaxValue::Absent);
            }
            return Ok(self
                .ensure_qualified()
                .get(&SpanKey::from(span))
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
        schemas::kind_bits(self.tables, node.raw.kind_id())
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
                    self.instruments.measure(TreePoint::Comments.into(), || {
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
        table
            .anchors
            .get(&target_span)
            .copied()
            .map_or(NodeLookup::Absent, NodeLookup::Found)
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
        let HsNode { .. } = entry;
        Err(WalkError::Unsupported)
    }
}
