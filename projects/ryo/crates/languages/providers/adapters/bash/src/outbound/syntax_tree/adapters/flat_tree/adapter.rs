//! Zero-copy pure-Rust flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for Bash.

use super::constants::{IDENTITY_BASH3, IDENTITY_BASH4, IDENTITY_BASH5};
use super::passes::facts::BorrowedFactLookup;
use super::passes::parser_frames::ParseFrame;
use super::passes::{bindings, expr_key, facts, flatten, parser, tokens};
use super::schemas;
use super::types::{
    BashBindings, BashNode, CommentScratch, CommentSpan, FlatBashNode, FlatToken,
    FlatTreeInput, FlatTreeStorage, OwnedText, ParseFailure, SourceText,
};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::settings::{Settings, Version};
use core::cell::{OnceCell, RefCell};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::{
    LexicalScopeServicePort, ScopeSessionServicePort as _,
};
use ryo_language::walk::concepts::lexical_scope::schema::{AnchorSpan, SemanticAnchorQuery};
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    KindMask, NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, UNSUPPORTED_TOKEN_KIND_MASKS, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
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
pub(super) trait SyntaxTreeViewServicePort<'a, I, B>
where
    B: LexicalScopeServicePort,
{
    /// Borrowed read-only syntax-tree view for one parsed Bash file.
    type View<'ast>: SyntaxTreeServicePort + From<FlatTreeInput<'ast, I, B>>
    where
        'a: 'ast,
        I: 'ast,
        B: 'ast;
}

/// Pure-Rust flat-preorder Bash syntax-tree adapter (zero C FFI, O(1) stack).
#[derive(Clone)]
pub(super) struct SyntaxTreeFlatTreeAdapter<I, G> {
    /// Configured Bash language settings.
    settings: Settings,
    /// Exclusive measurement kit injected at link time.
    instruments: I,
    /// Field-code encoder injected by the provider.
    nodes: G,
}

impl<I, G> SyntaxTreeFlatTreeAdapter<I, G>
where
    I: Instruments,
{
    /// Bind the adapter to Bash settings, instruments, and field-code service.
    pub(super) const fn new(settings: Settings, instruments: I, nodes: G) -> Self {
        Self {
            settings,
            instruments,
            nodes,
        }
    }
}

impl<I, G> SyntaxTreeOutboundPort for SyntaxTreeFlatTreeAdapter<I, G>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    type Storage = FlatTreeStorage<ParseFrame>;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = FlatTreeSessionService<'a, I, G, C>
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
                    Version::Bash3 => IDENTITY_BASH3,
                    Version::Bash4 => IDENTITY_BASH4,
                    Version::Bash5 => IDENTITY_BASH5,
                })
            })
    }
}

/// Bound per-worker session lending one borrowed `FlatTreeReader` per Bash file.
pub(super) struct FlatTreeSessionService<'a, I, G, C> {
    /// Owning adapter with settings and instruments.
    adapter: &'a SyntaxTreeFlatTreeAdapter<I, G>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable pure-Rust parser and flat-AST storage.
    storage: &'a mut FlatTreeStorage<ParseFrame>,
}

impl<'a, I, G, C>
    From<(
        &'a SyntaxTreeFlatTreeAdapter<I, G>,
        TreeSessionContext<'a, C, FlatTreeStorage<ParseFrame>>,
    )> for FlatTreeSessionService<'a, I, G, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeFlatTreeAdapter<I, G>,
            TreeSessionContext<'a, C, FlatTreeStorage<ParseFrame>>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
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

impl<I, B, V> PreorderWalkServicePort
    for FlatPreorderWalkService<'_, FlatTreeReader<'_, I, B>, V>
where
    I: Instruments,
    B: LexicalScopeServicePort,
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
pub(super) struct FlatTreeReader<'ast, I, B>
where
    B: LexicalScopeServicePort,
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
    /// Shared lexical scope service opening per-file sessions.
    scopes: &'ast B,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily built Bash scope and variable/function binding table with O(1) anchors.
    bindings: OnceCell<BashBindings<B::Session>>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<OwnedText>,
}

impl<'ast, I, B> From<FlatTreeInput<'ast, I, B>> for FlatTreeReader<'ast, I, B>
where
    B: LexicalScopeServicePort,
{
    fn from(input: FlatTreeInput<'ast, I, B>) -> Self {
        Self {
            nodes: input.nodes,
            tokens: input.tokens,
            comment_spans: input.comment_spans,
            token_kinds: input.token_kinds,
            source: input.source,
            source_len: input.source_len,
            instruments: input.instruments,
            scopes: input.scopes,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            bindings: OnceCell::new(),
            expr_key_scratch: RefCell::new(OwnedText(String::new())),
        }
    }
}

impl<I, B> FlatTreeReader<'_, I, B>
where
    I: Instruments,
    B: LexicalScopeServicePort,
{
    /// Lazily initialize the Bash lexical scope service and O(1) anchor map for this file.
    fn ensure_bindings(&self) -> &BashBindings<B::Session> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(TreePoint::Bindings.into(), || {
                let root_span = ByteSpan {
                    start: Offset::from(0_u32),
                    end: self.source_len,
                };
                let mut table = BashBindings {
                    scope: self.scopes.open(root_span),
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

impl<I, B> SyntaxTreeServicePort for FlatTreeReader<'_, I, B>
where
    I: Instruments,
    B: LexicalScopeServicePort,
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
        ryo_language::collect_tree_tokens!(self, node, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        ryo_language::collect_tree_tokens!(self, self.root(), selection, out);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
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

impl<'a, I, G, C> SyntaxTreeSessionServicePort for FlatTreeSessionService<'a, I, G, C>
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
    C: TreeConsumerServicePort,
    Self: SyntaxTreeViewServicePort<'a, I, C::Scopes>,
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
        let scopes = self.consumer.lexical_scopes();
        let walk_result = {
            let view = <Self as SyntaxTreeViewServicePort<'_, I, C::Scopes>>::View::from(
                FlatTreeInput {
                    nodes: &local_storage.nodes,
                    tokens: &local_storage.tokens,
                    comment_spans: &local_storage.comment_spans,
                    token_kinds,
                    source: SourceText(text),
                    source_len,
                    instruments: &self.adapter.instruments,
                    scopes: &scopes,
                    comments: &mut local_storage.comments,
                },
            );
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        *self.storage = local_storage;
        schemas::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}
