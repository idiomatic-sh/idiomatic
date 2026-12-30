//! Zero-copy pure-Rust flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for Bash.

use super::constants::{EXPR_KEY_SCRATCH_CAP, IDENTITY_BASH3, IDENTITY_BASH4, IDENTITY_BASH5};
use super::passes::facts::BorrowedFactLookup;
use super::passes::parser_frames::ParseFrame;
use super::passes::{bindings, expr_key, facts, flatten, parser, tokens};
use super::schemas;
use super::types::{
    BashBindings, BashNode, CommentScratch, CommentSpan, FlatBashNode, FlatParseView, FlatToken,
    FlatTreeInput, FlatTreeStorage, OwnedText, ParseFailure, SourceText,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::BashSessionState;
use crate::settings::{BashVersion, Settings};
use core::cell::{OnceCell, RefCell};
use core::marker::PhantomData;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{AnchorSpan, SemanticAnchorQuery};
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    KindMask, NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, PointName,
    SyntaxAcceptance, SyntaxProperty,
};

/// Exclusive measurement points owned by `flat_tree`.
enum TreePoint {
    /// Allocate worker-local parser storage.
    Storage,
    /// Query static Bash syntax-tree provider capabilities.
    Capabilities,
    /// Query stable provider identity digest for the configured Bash dialect.
    ProviderIdentity,
    /// Parse one Bash file via the pure-Rust iterative flat-preorder parser.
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
            TreePoint::Capabilities => {
                concat!(module_path!(), stringify!(.), stringify!(capabilities)).into()
            }
            TreePoint::ProviderIdentity => {
                concat!(module_path!(), stringify!(.), stringify!(provider_identity)).into()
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

/// Internal view-binding contract mapping `FlatTreeSessionService` to its borrowed `SyntaxTreeServicePort`.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax-tree view for one parsed Bash file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;

    /// Construct a borrowed read-only syntax-tree view over one validated flat Bash tree.
    fn view<'ast>(&self, parsed: FlatParseView<'ast>) -> Self::View<'ast>
    where
        'a: 'ast;
}

/// Pure-Rust flat-preorder Bash syntax-tree adapter (zero C FFI, O(1) stack).
pub(super) struct SyntaxTreeFlatTreeAdapter<I, G, F, S> {
    /// Configured Bash language settings.
    settings: Settings,
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// Field-code encoder injected by the provider.
    nodes: G,
    /// Shared zero-sized factory producing per-file `LexicalScopeServicePort` instances.
    scope_factory: F,
    /// Marker tying the concrete `LexicalScopeServicePort` type.
    scope_marker: PhantomData<fn() -> S>,
}

impl<I: Clone, G: Clone, F: Clone, S> Clone for SyntaxTreeFlatTreeAdapter<I, G, F, S> {
    fn clone(&self) -> Self {
        Self {
            settings: self.settings,
            instruments: self.instruments.clone(),
            nodes: self.nodes.clone(),
            scope_factory: self.scope_factory.clone(),
            scope_marker: PhantomData,
        }
    }
}

impl<I, G, F, S> SyntaxTreeFlatTreeAdapter<I, G, F, S>
where
    I: Instruments,
{
    /// Bind the adapter to Bash settings, instruments, field-code service, and scope factory.
    pub(super) const fn new(
        settings: Settings,
        instruments: I,
        nodes: G,
        scope_factory: F,
    ) -> Self {
        Self {
            settings,
            instruments,
            nodes,
            scope_factory,
            scope_marker: PhantomData,
        }
    }
}

impl<I, G, F, S> SyntaxTreeOutboundPort for SyntaxTreeFlatTreeAdapter<I, G, F, S>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Storage = FlatTreeStorage<ParseFrame>;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FlatTreeSessionService<'a, I, G, F, S, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TreePoint::Storage.into(), schemas::new_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(TreePoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        let version = self.settings.version();
        self.instruments
            .measure(TreePoint::ProviderIdentity.into(), || {
                NameText::from(match version {
                    BashVersion::Bash3 => IDENTITY_BASH3,
                    BashVersion::Bash4 => IDENTITY_BASH4,
                    BashVersion::Bash5 => IDENTITY_BASH5,
                })
            })
    }
}

/// Bound per-worker session lending one borrowed `FlatTreeReader` per Bash file.
pub(super) struct FlatTreeSessionService<'a, I, G, F, S, C> {
    /// Owning adapter with settings and instruments.
    adapter: &'a SyntaxTreeFlatTreeAdapter<I, G, F, S>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable pure-Rust parser and flat-AST storage.
    storage: &'a mut FlatTreeStorage<ParseFrame>,
}

impl<'a, I, G, F, S, C>
    From<(
        &'a SyntaxTreeFlatTreeAdapter<I, G, F, S>,
        BashSessionState<'a, C, FlatTreeStorage<ParseFrame>>,
    )> for FlatTreeSessionService<'a, I, G, F, S, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeFlatTreeAdapter<I, G, F, S>,
            BashSessionState<'a, C, FlatTreeStorage<ParseFrame>>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

impl<'a, I, G, F, S, C> SyntaxTreeViewServicePort<'a> for FlatTreeSessionService<'a, I, G, F, S, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    F: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type View<'ast>
        = FlatTreeReader<'ast, I, F, S>
    where
        'a: 'ast;

    #[inline]
    fn view<'ast>(&self, parsed: FlatParseView<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(FlatTreeInput {
            nodes: parsed.nodes,
            tokens: parsed.tokens,
            comment_spans: parsed.comment_spans,
            token_kinds: parsed.token_kinds,
            source: parsed.source,
            source_len: parsed.source_len,
            instruments: &self.adapter.instruments,
            scope_factory: &self.adapter.scope_factory,
            comments: parsed.comments,
            scope_marker: PhantomData,
        })
    }
}

/// Bound linear-array preorder traversal session pairing `FlatTreeReader` with one engine visitor.
pub(super) struct FlatPreorderWalkService<'a, T, V> {
    /// Borrowed Bash syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for FlatPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, F, S, V> PreorderWalkServicePort
    for FlatPreorderWalkService<'_, FlatTreeReader<'_, I, F, S>, V>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
    V: PreorderVisitorServicePort<BashNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let (nodes, source_len) = (self.tree.nodes, self.tree.source_len);
        let (mut leaves, mut struct_depth, mut idx) =
            (Vec::with_capacity(64_usize), 0_usize, 0_usize);
        while idx < nodes.len() || !leaves.is_empty() {
            if let Some(&(end, node, structural)) = leaves.last()
                && end <= idx
            {
                let popped = leaves.pop();
                debug_assert!(popped.is_some(), "leaves stack checked non-empty");
                if structural == Flag::Raised {
                    struct_depth = struct_depth.saturating_sub(1_usize);
                }
                self.visitor.leave(node);
                continue;
            }
            let Some(&flat) = nodes.get(idx) else { break };
            let kind = schemas::node_kind_bits(flat.kind);
            let leaf = schemas::is_leaf(flat.kind);
            let end = schemas::u32_to_usize(flat.subtree_end.0)
                .clamp(idx.saturating_add(1_usize), nodes.len());
            let interest = if struct_depth > 0_usize {
                self.visitor.structural_interest(kind)
            } else {
                self.visitor.interest(kind)
            };
            idx = match interest {
                NodeInterest::SkipSubtree => end,
                NodeInterest::DescendOnly => {
                    if leaf == Flag::Lowered {
                        idx.saturating_add(1_usize)
                    } else {
                        end
                    }
                }
                NodeInterest::AncestorsOnly if leaf == Flag::Raised => end,
                NodeInterest::Visit if leaf == Flag::Raised => {
                    let node = BashNode(schemas::checked_u32(idx)?);
                    self.visitor
                        .visit_leaf(node, schemas::node_facts(flat, source_len))?;
                    end
                }
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let node = BashNode(schemas::checked_u32(idx)?);
                    let dec = if interest == NodeInterest::AncestorsOnly {
                        self.visitor.enter_ancestor(node, kind)?
                    } else {
                        self.visitor
                            .enter(node, schemas::node_facts(flat, source_len))?
                    };
                    match dec {
                        WalkDecision::Descend => {
                            leaves.push((end, node, Flag::Lowered));
                            idx.saturating_add(1_usize)
                        }
                        WalkDecision::DescendStructuralOnly => {
                            struct_depth = struct_depth.saturating_add(1_usize);
                            leaves.push((end, node, Flag::Raised));
                            idx.saturating_add(1_usize)
                        }
                        WalkDecision::SkipSubtree => end,
                    }
                }
            };
        }
        Ok(())
    }
}

/// Read-only pure language-fact view over one validated flat preorder Bash AST slice.
pub(super) struct FlatTreeReader<'ast, I, F, S>
where
    S: LexicalScopeServicePort,
{
    /// Validated flat preorder Bash AST nodes.
    nodes: &'ast [FlatBashNode],
    /// Direct lexical tokens in source byte order.
    tokens: &'ast [FlatToken],
    /// `#` comment spans captured during parsing.
    comment_spans: &'ast [CommentSpan],
    /// Exact bitset of lexical token kinds present in the file.
    token_kinds: KindMask,
    /// Validated UTF-8 source text.
    source: SourceText<'ast>,
    /// Source byte length for root span.
    source_len: Offset,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Shared lexical scope service factory closure.
    scope_factory: &'ast F,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily built Bash scope and variable/function binding table with O(1) anchors.
    bindings: OnceCell<BashBindings<S>>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<OwnedText>,
}

impl<'ast, I, F, S> From<FlatTreeInput<'ast, I, F, S>> for FlatTreeReader<'ast, I, F, S>
where
    S: LexicalScopeServicePort,
{
    fn from(input: FlatTreeInput<'ast, I, F, S>) -> Self {
        Self {
            nodes: input.nodes,
            tokens: input.tokens,
            comment_spans: input.comment_spans,
            token_kinds: input.token_kinds,
            source: input.source,
            source_len: input.source_len,
            instruments: input.instruments,
            scope_factory: input.scope_factory,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            bindings: OnceCell::new(),
            expr_key_scratch: RefCell::new(OwnedText(String::new())),
        }
    }
}

impl<I, F, S> FlatTreeReader<'_, I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    /// Lazily initialize the Bash lexical scope service and O(1) anchor map for this file.
    fn ensure_bindings(&self) -> &BashBindings<S> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(TreePoint::Bindings.into(), || {
                let root_span = ByteSpan {
                    start: Offset::from(0_u32),
                    end: self.source_len,
                };
                let mut table = BashBindings {
                    scope: (self.scope_factory)(self.instruments.clone(), root_span),
                    anchors: FxHashMap::with_capacity_and_hasher(0_usize, FxBuildHasher),
                };
                let actions =
                    bindings::collect_binding_actions(self.nodes, self.source, self.source_len);
                for action in &actions {
                    table.apply_action(action);
                }
                table
            })
        })
    }
}

impl<I, F, S> SyntaxTreeServicePort for FlatTreeReader<'_, I, F, S>
where
    I: Instruments,
    F: Fn(I, ByteSpan) -> S,
    S: LexicalScopeServicePort,
{
    type Node = BashNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FlatPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        BashNode(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        schemas::node_facts(schemas::require_node(self.nodes, node), self.source_len)
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::is_leaf(schemas::require_node(self.nodes, node).kind)
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        schemas::require_node(self.nodes, node).edges
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        schemas::node_operator(schemas::require_node(self.nodes, node))
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        schemas::push_children(self.nodes, node, &mut out.0);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        schemas::push_field_children(self.nodes, node, field, &mut out.0);
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        schemas::field_child(self.nodes, node, field)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        tokens::push_node_tokens(
            self.nodes,
            self.tokens,
            node,
            self.source_len,
            selection,
            &mut out.0,
        );
    }

    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        match facts::borrowed_fact_lookup(self.nodes, node, self.source, property) {
            BorrowedFactLookup::Found(text) => {
                return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                    text.0.as_bytes(),
                )));
            }
            BorrowedFactLookup::Absent => return Ok(SyntaxFactBytes::Absent),
            BorrowedFactLookup::Delegate => {}
        }
        if property == SyntaxProperty::ExpressionKey {
            let mut scratch = core::mem::replace(
                &mut *self.expr_key_scratch.borrow_mut(),
                OwnedText(String::new()),
            );
            let found = expr_key::write_expression_key(
                self.nodes,
                self.tokens,
                node,
                self.source,
                &mut scratch,
            );
            let outcome = if found == Flag::Raised {
                SyntaxFactBytes::from(scratch.0.as_str())
            } else {
                SyntaxFactBytes::Absent
            };
            scratch.0.clear();
            if scratch.0.capacity() > EXPR_KEY_SCRATCH_CAP {
                scratch.0.shrink_to(EXPR_KEY_SCRATCH_CAP);
            }
            *self.expr_key_scratch.borrow_mut() = scratch;
            return Ok(outcome);
        }
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            Ok(SyntaxFactBytes::Text(text))
        } else {
            Ok(SyntaxFactBytes::Absent)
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
            let span = schemas::flat_span(schemas::require_node(self.nodes, node), self.source_len);
            return Ok(self.ensure_bindings().scope.query(span, property));
        }
        facts::node_fact(self.nodes, self.tokens, node, self.source, property)
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_token_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let owner_span =
            schemas::flat_span(schemas::require_node(self.nodes, owner), self.source_len);
        if owner_span == token.span {
            return self.fact(owner, property);
        }
        Ok(SyntaxValue::Absent)
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        schemas::node_kind_bits(schemas::require_node(self.nodes, node).kind)
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        if span.start > span.end {
            out.0.clear();
            return;
        }
        let mut stack = vec![node];
        let mut children = NodeList(Vec::new());
        while let Some(cur) = stack.pop() {
            self.tokens(cur, selection, out);
            if self.is_leaf(cur) == Flag::Lowered {
                children.0.clear();
                self.children(cur, &mut children);
                stack.extend(children.0.iter().rev().copied());
            }
        }
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let mut stack = vec![self.root()];
        let mut children = NodeList(Vec::new());
        while let Some(cur) = stack.pop() {
            self.tokens(cur, selection, out);
            if self.is_leaf(cur) == Flag::Lowered {
                children.0.clear();
                self.children(cur, &mut children);
                stack.extend(children.0.iter().rev().copied());
            }
        }
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.token_kinds[kind]
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            let mut slot = self.comments_scratch.borrow_mut();
            match core::mem::replace(&mut *slot, CommentScratch::Taken) {
                CommentScratch::Available(buf) => {
                    self.instruments.measure(TreePoint::Comments.into(), || {
                        schemas::collect_comments_into(self.comment_spans, self.source, buf)
                    })
                }
                CommentScratch::Taken => &[],
            }
        })
    }

    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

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
            span: schemas::flat_span(schemas::require_node(self.nodes, node), self.source_len),
            edge,
        }) else {
            return NodeLookup::Absent;
        };
        match table.anchors.get(&target_span) {
            Some(&target) => NodeLookup::Found(target),
            None => NodeLookup::Absent,
        }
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
        bindings::push_ancestors(self.nodes, target, &mut ancestors.0);
        NodeLookup::Found(target)
    }

    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
}

impl<I, G, F, S, C> SyntaxTreeSessionServicePort for FlatTreeSessionService<'_, I, G, F, S, C>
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
        let version = self.adapter.settings.version();
        let bytes = <&[u8]>::from(source);
        let source_len = schemas::validate_source_len(bytes.len())?;
        let Ok(text) = str::from_utf8(bytes) else {
            schemas::reset_storage(self.storage);
            return Ok(SyntaxAcceptance::Rejected);
        };
        let root_field = self.adapter.nodes.field_code(Field::None);
        debug_assert_eq!(
            root_field,
            FieldCode::NO_FIELD,
            "root field code must equal FieldCode::NO_FIELD"
        );
        schemas::reset_storage(self.storage);
        let parse_res = self
            .adapter
            .instruments
            .measure(TreePoint::Parse.into(), || {
                parser::parse_into(SourceText(text), version, self.storage)
            });
        let token_kinds = match parse_res {
            Ok(mask) => mask,
            Err(ParseFailure::Syntax(err_span)) => {
                self.storage.diagnostics.push(err_span);
                for span in &self.storage.diagnostics {
                    self.consumer.syntax_diagnostic(*span);
                }
                schemas::reset_storage(self.storage);
                return Ok(SyntaxAcceptance::Rejected);
            }
            Err(ParseFailure::Library) => {
                schemas::reset_storage(self.storage);
                return Err(WalkError::Library);
            }
        };

        if let Err(err) = flatten::validate_flat_tree(
            &self.storage.nodes,
            &self.storage.tokens,
            &self.storage.comment_spans,
            SourceText(text),
        ) {
            schemas::reset_storage(self.storage);
            return Err(err);
        }

        let mut local_storage = core::mem::replace(&mut *self.storage, schemas::new_storage());
        let walk_result = {
            let view = self.view(FlatParseView {
                nodes: &local_storage.nodes,
                tokens: &local_storage.tokens,
                comment_spans: &local_storage.comment_spans,
                token_kinds,
                source: SourceText(text),
                source_len,
                comments: &mut local_storage.comments,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        *self.storage = local_storage;
        schemas::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}
