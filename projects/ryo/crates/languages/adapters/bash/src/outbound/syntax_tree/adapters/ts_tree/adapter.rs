//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `tree-sitter-bash`.

use super::passes::bindings::NAMESPACE_VAR;
use super::passes::{bindings, facts, tokens};
use super::schemas;
use super::types::{
    BashBindings, BashNode, GrammarTables, ScopeAction, SourceText, TsParseView, TsTreeInput,
    TsTreeStorage,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{BashVersion, Settings};
use core::cell::OnceCell;
use core::marker::PhantomData;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, DeclOutcome, DeclSpec, LexicalScopeId, RefSpec, SemanticAnchorQuery,
    SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, FlowRegion, RawComment, SyntaxValue,
};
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
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, PointName,
    SyntaxAcceptance, SyntaxProperty, TokenDemand,
};
use std::borrow::Cow;
use std::collections::HashMap;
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
            TreePoint::Storage => concat!(module_path!(), stringify!(.), stringify!(storage)).into(),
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

/// Local read-only syntax-tree view factory bound to one Bash session.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax-tree view for one parsed Bash file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;

    /// Construct a borrowed read-only syntax-tree view over one parsed Bash tree.
    fn view<'ast>(&self, parsed: TsParseView<'ast>) -> Self::View<'ast>
    where
        'a: 'ast;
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
        self.instruments.measure(TreePoint::Storage.into(), || {
            schemas::new_storage(&self.language)
        })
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

impl<'a, I, G, F, S, C> SyntaxTreeViewServicePort<'a> for TsTreeSessionService<'a, I, G, F, S, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type View<'ast>
        = TsTreeReader<'ast, I, G, F, S>
    where
        'a: 'ast;

    #[inline]
    fn view<'ast>(&self, parsed: TsParseView<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(TsTreeInput {
            tree: parsed.tree,
            source: parsed.source,
            source_len: parsed.source_len,
            demand: parsed.demand,
            flow: parsed.flow,
            tables: self.adapter.tables.as_ref(),
            nodes: &self.adapter.nodes,
            instruments: &self.adapter.instruments,
            scope_factory: &self.adapter.scope_factory,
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
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length for root span.
    source_len: Offset,
    /// Active lexical token demand.
    demand: TokenDemand,
    /// Active CFG flow demand.
    flow: FlowDemand,
    /// Precomputed O(1) grammar tables.
    tables: &'ast GrammarTables,
    /// Field-code encoder.
    nodes: &'ast G,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Shared lexical scope service factory closure.
    scope_factory: &'ast F,
    /// Lazy exact bitset of lexical token kinds present in `tree`.
    token_kinds: OnceCell<KindMask>,
    /// Lazily materialized comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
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
            source: input.source,
            source_len: input.source_len,
            demand: input.demand,
            flow: input.flow,
            tables: input.tables,
            nodes: input.nodes,
            instruments: input.instruments,
            scope_factory: input.scope_factory,
            token_kinds: OnceCell::new(),
            comments: OnceCell::new(),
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
    /// Lazily build or borrow the shared lexical scope service and O(1) declaration anchors.
    fn ensure_bindings(&self) -> &BashBindings<'ast, S> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(TreePoint::Bindings.into(), || {
                let root_span = schemas::node_span(self.tree.root_node(), self.source_len);
                let mut scope = (self.scope_factory)(self.instruments.clone(), root_span);
                let actions = bindings::collect_binding_actions(
                    self.tree,
                    self.source,
                    self.source_len,
                    self.tables,
                );
                let mut anchors = HashMap::new();
                for action in actions {
                    match action {
                        ScopeAction::PushScope(span) => {
                            let _: LexicalScopeId = scope.push_scope(span);
                        }
                        ScopeAction::PopScope => {
                            let _: LexicalScopeId = scope.pop_scope();
                        }
                        ScopeAction::RecordNodeScope(span) => scope.record_node_scope(span),
                        ScopeAction::Declare {
                            namespace, name, category, decl_span, node_span, placement, anchor,
                        } => {
                            let spec = DeclSpec {
                                namespace,
                                name: NameText::from(name),
                                kind: NameText::from(category),
                                decl_span,
                                node_span,
                                placement,
                            };
                            if let DeclOutcome::Primary(_) = scope.declare(spec) {
                                anchors.extend([(node_span, anchor)]);
                            }
                        }
                        ScopeAction::RecordRef {
                            namespace, name, span, access, builtin,
                        } => {
                            let _: SymbolResolution = scope.record_ref(RefSpec {
                                namespace, name: NameText::from(name), span, access, builtin,
                            });
                        }
                        ScopeAction::RefOrDeclare {
                            name, decl_span, node_span, ref_access, category, placement, builtin, anchor,
                        } => {
                            scope.record_node_scope(decl_span);
                            let probe = RefSpec {
                                namespace: NAMESPACE_VAR, name: NameText::from(name), span: decl_span,
                                access: BindingAccess::Declaration, builtin,
                            };
                            if matches!(scope.record_ref(probe), SymbolResolution::Symbol(_)) {
                                let _: SymbolResolution = scope.record_ref(RefSpec {
                                    namespace: NAMESPACE_VAR, name: NameText::from(name),
                                    span: decl_span, access: ref_access, builtin,
                                });
                            } else if let DeclOutcome::Primary(_) = scope.declare(DeclSpec {
                                namespace: NAMESPACE_VAR, name: NameText::from(name),
                                kind: NameText::from(category), decl_span, node_span, placement,
                            }) {
                                anchors.extend([(node_span, anchor)]);
                            } else {
                                // Redeclaration keeps the primary anchor.
                            }
                        }
                        ScopeAction::ArithReadIfUndeclared { name, span, builtin } => {
                            let query = SemanticAnchorQuery { span, edge: SemanticEdge::Declaration };
                            if scope.semantic_anchor(query) == AnchorSpan::Absent {
                                scope.record_node_scope(span);
                                let _: SymbolResolution = scope.record_ref(RefSpec {
                                    namespace: NAMESPACE_VAR, name: NameText::from(name), span,
                                    access: BindingAccess::Read, builtin,
                                });
                            }
                        }
                    }
                }
                BashBindings { scope, anchors }
            })
        })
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
        let mut stack = Vec::with_capacity(64_usize);
        let mut kids = Vec::with_capacity(16_usize);
        stack.push(TsWalkFrame::Enter(self.tree.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                TsWalkFrame::Leave(node) => self.visitor.leave(node),
                TsWalkFrame::Enter(node) => {
                    let node_facts = self.tree.node(node);
                    let leaf = self.tree.is_leaf(node);
                    let descend = match self.visitor.interest(node_facts.kind) {
                        NodeInterest::SkipSubtree => Flag::Lowered,
                        NodeInterest::DescendOnly => {
                            if leaf == Flag::Lowered {
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                        NodeInterest::AncestorsOnly if leaf == Flag::Raised => Flag::Lowered,
                        NodeInterest::Visit if leaf == Flag::Raised => {
                            self.visitor.visit_leaf(node, node_facts)?;
                            Flag::Lowered
                        }
                        NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                            if self.visitor.enter(node, node_facts)? == WalkDecision::Descend {
                                stack.push(TsWalkFrame::Leave(node));
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.clear();
                        self.tree.children(node, &mut kids);
                        for &child in kids.iter().rev() {
                            stack.push(TsWalkFrame::Enter(child));
                        }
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
        }
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: schemas::kind_bits(self.tables, node.raw.kind_id()),
            field: node.field_code,
            tag: schemas::operator_tag(node.raw, self.tables),
            span: schemas::node_span(node.raw, self.source_len),
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::is_leaf(self.tables, node.raw.kind_id())
    }

    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        let mut prev_cursor = node.raw.prev_named_sibling();
        let mut has_prev = Flag::Lowered;
        while let Some(sib) = prev_cursor {
            if schemas::is_ast(self.tables, sib.kind_id()) == Flag::Raised {
                has_prev = Flag::Raised;
                break;
            }
            prev_cursor = sib.prev_named_sibling();
        }
        let mut next_cursor = node.raw.next_named_sibling();
        let mut has_next = Flag::Lowered;
        while let Some(sib) = next_cursor {
            if schemas::is_ast(self.tables, sib.kind_id()) == Flag::Raised {
                has_next = Flag::Raised;
                break;
            }
            next_cursor = sib.next_named_sibling();
        }
        match (has_prev, has_next) {
            (Flag::Lowered, Flag::Lowered) => SiblingEdges::Neither,
            (Flag::Lowered, Flag::Raised) => SiblingEdges::NoPrev,
            (Flag::Raised, Flag::Lowered) => SiblingEdges::NoNext,
            (Flag::Raised, Flag::Raised) => SiblingEdges::Both,
        }
    }

    fn operator(&self, node: Self::Node) -> NodeOperator {
        schemas::node_operator(node.raw, self.tables)
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        if schemas::is_leaf(self.tables, node.raw.kind_id()) == Flag::Raised {
            return;
        }
        let mut cursor = node.raw.walk();
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised {
                    let field_code = cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                        schemas::field_code(self.tables, raw_id.get())
                    });
                    out.push(BashNode {
                        raw: child,
                        field_code,
                    });
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if schemas::is_leaf(self.tables, node.raw.kind_id()) == Flag::Raised {
            return;
        }
        let target_ts_id = schemas::ts_field_id(self.tables, field);
        if target_ts_id == 0_u16 {
            return;
        }
        let mut cursor = node.raw.walk();
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised
                    && cursor.field_id().is_some_and(|raw_id| raw_id.get() == target_ts_id)
                {
                    out.push(BashNode {
                        raw: child,
                        field_code: field,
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
        let mut cursor = node.raw.walk();
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised
                    && cursor.field_id().is_some_and(|raw_id| raw_id.get() == target_ts_id)
                {
                    let bash_child = BashNode {
                        raw: child,
                        field_code: field,
                    };
                    match found {
                        FieldChild::Absent => found = FieldChild::Single(bash_child),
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
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        tokens::push_node_tokens(node.raw, self.tables, selection, out);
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
            let span = schemas::node_span(node.raw, self.source_len);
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
        if schemas::node_span(owner.raw, self.source_len) == token.span {
            return self.fact(owner, property);
        }
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        if !self.tree.root_node().has_error() {
            out.reserve(0_usize);
        }
    }

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.demand == TokenDemand::NodesOnly {
            return Flag::Lowered;
        }
        let source_empty = if self.source.0.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let mask = self
            .token_kinds
            .get_or_init(|| tokens::collect_token_kinds(self.tree, source_empty, self.tables));
        mask[kind]
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(TreePoint::Comments.into(), || {
                schemas::collect_comments(self.tree, self.source)
            })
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
        match self.flow {
            FlowDemand::Dormant | FlowDemand::Active => Err(WalkError::Unsupported),
        }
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
            span: schemas::node_span(node.raw, self.source_len),
            edge,
        }) else {
            return NodeLookup::Absent;
        };
        let Some(&target) = table.anchors.get(&target_span) else {
            return NodeLookup::Absent;
        };
        if track_ancestors == Flag::Raised {
            bindings::push_ancestors(target.raw, self.tables, ancestors);
        }
        NodeLookup::Found(target)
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
        demand: TokenDemand,
        flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if file.0.as_bytes().contains(&0_u8) || self.storage.ready == Flag::Lowered {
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
        let parsed = kit.measure(TreePoint::Parse.into(), || {
            self.storage.parser.parse(text.as_ref(), None)
        });
        let Some(tree) = parsed else {
            return Err(WalkError::Library);
        };
        let mut errors = Vec::new();
        schemas::collect_syntax_errors(&tree, &mut errors);
        for span in &errors {
            self.consumer.syntax_diagnostic(*span);
        }
        let accepted = if utf8_valid == Flag::Raised && errors.is_empty() {
            SyntaxAcceptance::Accepted
        } else {
            SyntaxAcceptance::Rejected
        };
        if accepted == SyntaxAcceptance::Rejected {
            return Ok(SyntaxAcceptance::Rejected);
        }
        let view = self.view(TsParseView {
            tree: &tree,
            source: SourceText(text.as_ref()),
            source_len,
            demand,
            flow,
        });
        C::Walk::from((&mut *self.consumer, &view)).run()?;
        Ok(accepted)
    }
}
