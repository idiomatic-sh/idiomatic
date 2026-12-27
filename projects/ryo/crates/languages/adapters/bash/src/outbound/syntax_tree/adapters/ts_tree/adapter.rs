//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `tree-sitter-bash`.

mod scope_bindings;

use super::passes::{bindings, facts, tokens};
use super::schemas;
use super::types::{
    AstChildCursor, BashBindings, BashNode, CommentScratch, FactMiss, GrammarTables, RootNodeId,
    SourceText, TsParseView, TsTreeInput, TsTreeStorage,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{BashVersion, Settings};
use core::cell::{OnceCell, RefCell, RefMut};
use core::marker::PhantomData;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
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
use tree_sitter::{Language, Tree};

/// Exclusive measurement points owned by `ts_tree`.
enum TreePoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Parse one Bash file via `tree-sitter-bash`.
    Parse,
    /// Lazily materialize file comments on demand.
    Comments,
    /// Lazily build Bash scopes and variable/function bindings for the file.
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
            TreePoint::Bindings => {
                concat!(module_path!(), stringify!(.), stringify!(bindings)).into()
            }
        }
    }
}

/// Local read-only syntax-tree view factory bound to one Bash adapter.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax-tree view for one parsed Bash file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Construct a borrowed read-only syntax-tree view over one parsed Bash tree.
    fn view<'ast>(&'ast self, parsed: TsParseView<'ast>) -> Self::View<'ast>;
}

/// Zero-shadow-tree Bash syntax-tree adapter backed by `tree-sitter-bash`.
pub(super) struct SyntaxTreeTsTreeAdapter<I, G, F, S> {
    /// Configured Bash language settings.
    settings: Settings,
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// Field-code encoder injected by the provider.
    nodes: G,
    /// Preloaded `tree-sitter-bash` language grammar handle.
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
    /// Bind the adapter to Bash settings, instruments, field-code service, and scope factory.
    pub(super) fn new(settings: Settings, instruments: I, nodes: G, scope_factory: F) -> Self {
        let language = Language::new(tree_sitter_bash::LANGUAGE);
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
        match self.settings.version() {
            BashVersion::Bash3 => String::from("bash:ts_tree:version=Bash3"),
            BashVersion::Bash4 => String::from("bash:ts_tree:version=Bash4"),
            BashVersion::Bash5 => String::from("bash:ts_tree:version=Bash5"),
        }
    }
}

/// Bound per-worker session lending one borrowed `TsTreeReader` per Bash file.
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
    cursor: OnceCell<RefCell<AstChildCursor<'ast>>>,
    /// Lazy exact bitset of lexical token kinds present in `tree`.
    token_kinds: OnceCell<KindMask>,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily built Bash scope and variable/function binding table with O(1) anchors.
    bindings: OnceCell<BashBindings<'ast, S>>,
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
            bindings: OnceCell::new(),
        }
    }
}

impl<'ast, I, G, F, S> TsTreeReader<'ast, I, G, F, S>
where
    S: LexicalScopeServicePort,
{
    /// Borrow the lazily initialized reusable per-file `TreeCursor`.
    #[inline]
    fn borrow_cursor(&self) -> RefMut<'_, AstChildCursor<'ast>> {
        self.cursor
            .get_or_init(|| RefCell::new(AstChildCursor(self.tree.root_node().walk())))
            .borrow_mut()
    }
}

/// Preorder traversal frame for `TsPreorderWalkService`.
enum TsWalkFrame<'ast> {
    /// Enter or visit `BashNode`.
    Enter(BashNode<'ast>),
    /// Leave `BashNode` after all descendants finish.
    Leave(BashNode<'ast>),
}

/// Bound preorder traversal session pairing a `TsTreeReader` with one engine visitor.
pub(crate) struct TsPreorderWalkService<'a, T, V> {
    /// Borrowed Bash syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, G, F, S, V> PreorderWalkServicePort
    for TsPreorderWalkService<'_, TsTreeReader<'ast, I, G, F, S>, V>
where
    I: Instruments,
    G: NodeServicePort,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
    V: PreorderVisitorServicePort<BashNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let mut cursor = AstChildCursor(root.raw.walk());
        let mut stack = Vec::with_capacity(64_usize);
        let mut kids = Vec::with_capacity(16_usize);
        stack.push(TsWalkFrame::Enter(root));
        while let Some(frame) = stack.pop() {
            match frame {
                TsWalkFrame::Leave(node) => self.visitor.leave(node),
                TsWalkFrame::Enter(node) => {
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
                                stack.push(TsWalkFrame::Leave(node));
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
                                stack.push(TsWalkFrame::Leave(node));
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.clear();
                        cursor.push_ast_children(node, self.tree.tables, &mut kids);
                        stack.extend(kids.iter().rev().copied().map(TsWalkFrame::Enter));
                    }
                }
            }
        }
        Ok(())
    }
}

impl<'ast, I, G, F, S> SyntaxTreeServicePort for TsTreeReader<'ast, I, G, F, S>
where
    I: Instruments,
    G: NodeServicePort,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    type Node = BashNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TsPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        let root_field = self.nodes.field_code(Field::None);
        BashNode {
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
        cursor.push_ast_children(node, self.tables, out);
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
        cursor.0.reset(node.raw);
        if cursor.0.goto_first_child() {
            loop {
                let child = cursor.0.node();
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised
                    && cursor
                        .0
                        .field_id()
                        .is_some_and(|raw_id| raw_id.get() == target_ts_id)
                {
                    out.push(BashNode {
                        raw: child,
                        field_code: field,
                        edges: SiblingEdges::Both,
                    });
                }
                if !cursor.0.goto_next_sibling() {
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
        cursor.0.reset(node.raw);
        if cursor.0.goto_first_child() {
            loop {
                let child = cursor.0.node();
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised
                    && cursor
                        .0
                        .field_id()
                        .is_some_and(|raw_id| raw_id.get() == target_ts_id)
                {
                    let bash_child = BashNode {
                        raw: child,
                        field_code: field,
                        edges: SiblingEdges::Both,
                    };
                    match found {
                        FieldChild::Absent => found = FieldChild::Single(bash_child),
                        FieldChild::Single(_) | FieldChild::Multiple => {
                            return FieldChild::Multiple;
                        }
                    }
                }
                if !cursor.0.goto_next_sibling() {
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
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            Ok(FactBytesMatch::Found(inspect(text.as_bytes())))
        } else {
            Ok(FactBytesMatch::Absent)
        }
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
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
            let span = schemas::node_span(node.raw, self.root_id, self.source_len);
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
                        schemas::collect_comments_into(self.tree, self.source, buf)
                    })
                }
                CommentScratch::Taken => &[],
            }
        })
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        schemas::logical_line_end(self.source, offset)
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let BashNode { .. } = entry;
        Err(WalkError::Unsupported)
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
}

impl<I, G, F, S, C> SyntaxTreeSessionServicePort for TsTreeSessionService<'_, I, G, F, S, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0_u8) {
            return Err(WalkError::Library);
        }
        match self.adapter.settings.version() {
            BashVersion::Bash3 | BashVersion::Bash4 | BashVersion::Bash5 => {}
        }
        let bytes = <&[u8]>::from(source);
        let source_len = match u32::try_from(bytes.len()) {
            Ok(len) => Offset::from(len),
            Err(err) => {
                debug_assert!(
                    !err.to_string().is_empty(),
                    "integer conversion error must carry a diagnostic"
                );
                return Err(WalkError::Library);
            }
        };
        let text = schemas::readable(source);
        let utf8_valid = if matches!(text, Cow::Borrowed(_)) {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let kit = &self.adapter.instruments;
        let parsed = {
            let parser = schemas::ensure_parser(self.storage, &self.adapter.language)?;
            kit.measure(TreePoint::Parse.into(), || {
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
        let accepted = if utf8_valid == Flag::Raised && self.storage.diagnostics.is_empty() {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        };
        if accepted == SyntaxAcceptance::Rejected {
            drop(tree);
            schemas::reset_storage(self.storage, bytes.len());
            return Ok(SyntaxAcceptance::Rejected);
        }
        let walk_result = {
            let view = self.adapter.view(TsParseView {
                tree: &tree,
                source: SourceText(text.as_ref()),
                source_len,
                comments: &mut self.storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        drop(tree);
        schemas::reset_storage(self.storage, bytes.len());
        walk_result?;
        Ok(accepted)
    }
}
