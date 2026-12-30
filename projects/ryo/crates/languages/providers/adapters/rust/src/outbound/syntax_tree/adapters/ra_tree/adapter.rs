//! Zero-copy `SyntaxTreeServicePort` implementation over `ra_ap_syntax::GreenNode`.

use super::constants::{MULTI_VALUED_FIELDS, PROVIDER_IDENTITY};
use super::passes::bindings::BindingEvent;
use super::passes::traversal::{ChildVisit, ChildVisitInput, RaTreePoint};
use super::passes::walk_helpers::{
    self, AnchorTarget, AnchorTrail, DecisionOutcome, FastFactBytes, LocateStep, RaWalkEvent,
    RaWalkStack, TrailBase,
};
use super::passes::walk_open::{self, ChildAction, ParsedRoot, ValidatedOpen};
use super::passes::{bindings, comments, directives, traversal};
use super::schemas;
use super::types::{
    BindingNodeFacts, FrameLeave, GreenView, NodePosition, PreparedView, QualifiedSpanKey,
    QualifiedText, RaBindings, RaFieldFilter, RaNode, RaTreeInput, RaTreeStorage, StructuralDepth,
};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::labels::types::Field;
use crate::domain::syntax::types::{Kind, LexemeText};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use crate::outbound::syntax_tree::types::RustSessionState;
use core::cell::OnceCell;
use core::marker::PhantomData;
use ra_ap_syntax::SyntaxKind;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::interface::ConnectionServicePort;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{DeclOutcome, SymbolResolution};
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FieldChild, FileSemanticSummary, KindMask, NodeFacts,
    NodeInterest, NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, TokenKindMasks, TokenSelection, TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use ryo_language::{MultiValuedFields, ProviderCapabilities};

/// Internal view-binding contract mapping `SyntaxTreeRaTreeReader` to its borrowed tree view.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed native syntax-tree view implementing `SyntaxTreeServicePort`.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;

    /// Bind one parsed Rowan green root into the reader's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&self, view: PreparedView<'ast>) -> Self::View<'ast>
    where
        'a: 'ast;
}

/// Zero-shadow-tree Rust syntax-tree adapter.
#[derive(Debug)]
pub(super) struct SyntaxTreeRaTreeAdapter<I, F, K, B, S> {
    /// Measuring kit injected at link time.
    instruments: I,
    /// Grammar field-role classifier injected by the provider.
    fields: F,
    /// Shared UTF-8 source validation service injected at the crate edge.
    connection: K,
    /// Shared zero-sized factory producing per-file `LexicalScopeServicePort` instances.
    scope_factory: B,
    /// Concrete per-file `LexicalScopeServicePort` type marker.
    scope_type: PhantomData<fn() -> S>,
}

impl<I: Clone, F: Clone, K: Clone, B: Clone, S> Clone for SyntaxTreeRaTreeAdapter<I, F, K, B, S> {
    fn clone(&self) -> Self {
        Self {
            instruments: self.instruments.clone(),
            fields: self.fields.clone(),
            connection: self.connection.clone(),
            scope_factory: self.scope_factory.clone(),
            scope_type: PhantomData,
        }
    }
}

impl<I: Instruments, F, K, B, S> SyntaxTreeRaTreeAdapter<I, F, K, B, S> {
    /// Bind the adapter to the provider's instruments, field classifier, connection, and scope factory.
    pub(super) const fn new(instruments: I, fields: F, connection: K, scope_factory: B) -> Self {
        Self {
            instruments,
            fields,
            connection,
            scope_factory,
            scope_type: PhantomData,
        }
    }
}

impl<I, F, K, B, S> SyntaxTreeOutboundPort for SyntaxTreeRaTreeAdapter<I, F, K, B, S>
where
    I: Instruments,
    F: FieldsServicePort + Send + Sync + 'static,
    K: ConnectionServicePort + Send + Sync + 'static,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Storage = RaTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SyntaxTreeRaTreeReader<'a, I, F, K, B, S, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(RaTreePoint::Storage.into(), walk_open::new_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(RaTreePoint::Capabilities.into(), || {
                let mut multi_valued_fields = MultiValuedFields::EMPTY;
                for field in MULTI_VALUED_FIELDS {
                    multi_valued_fields |= self.fields.field_bits(field);
                }
                traversal::capabilities(multi_valued_fields)
            })
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments
            .measure(RaTreePoint::ProviderIdentity.into(), || {
                NameText::from(PROVIDER_IDENTITY)
            })
    }
}

/// Bound per-worker session lending one borrowed `SyntaxTreeRaTreeService` per file.
pub(super) struct SyntaxTreeRaTreeReader<'a, I, F, K, B, S, C> {
    /// Owning adapter with instruments, field classifier, connection, and scope factory.
    adapter: &'a SyntaxTreeRaTreeAdapter<I, F, K, B, S>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable storage.
    storage: &'a mut RaTreeStorage,
}

impl<'a, I, F, K, B, S, C> SyntaxTreeViewServicePort<'a>
    for SyntaxTreeRaTreeReader<'a, I, F, K, B, S, C>
where
    I: Instruments,
    F: FieldsServicePort,
    K: ConnectionServicePort,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type View<'ast>
        = SyntaxTreeRaTreeService<'ast, I, F, B, S>
    where
        'a: 'ast;

    #[inline]
    fn view<'ast>(&self, view: PreparedView<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(RaTreeInput {
            root: view.root,
            source: view.source,
            bom: view.bom,
            fields: &self.adapter.fields,
            instruments: &self.adapter.instruments,
            scope_factory: &self.adapter.scope_factory,
        })
    }
}

impl<'a, I, F, K, B, S, C>
    From<(
        &'a SyntaxTreeRaTreeAdapter<I, F, K, B, S>,
        RustSessionState<'a, C, RaTreeStorage>,
    )> for SyntaxTreeRaTreeReader<'a, I, F, K, B, S, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeRaTreeAdapter<I, F, K, B, S>,
            RustSessionState<'a, C, RaTreeStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

impl<I, F, K, B, S, C> SyntaxTreeSessionServicePort for SyntaxTreeRaTreeReader<'_, I, F, K, B, S, C>
where
    I: Instruments,
    F: FieldsServicePort,
    K: ConnectionServicePort,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let valid = self.adapter.connection.validate_source(source);
        let (backing, bom) =
            match walk_open::validate_open_input(file, source, &valid, self.storage)? {
                ValidatedOpen::RejectedAt(span) => {
                    self.consumer.syntax_diagnostic(span);
                    return Ok(SyntaxAcceptance::Rejected);
                }
                ValidatedOpen::Ready { backing, bom } => (backing, bom),
            };
        let walk_result = {
            let slices = walk_open::resolve_open_slices(backing, self.storage, bom)?;
            let ParsedRoot::Accepted(root_syntax) = self
                .adapter
                .instruments
                .measure(RaTreePoint::Parse.into(), || {
                    walk_open::parse_error_free(slices.text)
                })
            else {
                traversal::reset_storage(self.storage);
                return Ok(SyntaxAcceptance::Rejected);
            };
            let tree = self.view(PreparedView {
                root: GreenView(root_syntax.green()),
                source: slices.repaired,
                bom,
            });
            C::Walk::from((&mut *self.consumer, &tree)).run()
        };
        traversal::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only pure language-fact view over one borrowed Rowan `GreenNodeData`.
pub(super) struct SyntaxTreeRaTreeService<'ast, I, F, B, S> {
    /// Borrowed immutable root green node view.
    root: GreenView<'ast>,
    /// Borrowed repaired UTF-8 source text aligned with token byte offsets.
    source: LexemeText<'ast>,
    /// Byte length of the leading UTF-8 BOM excluded from lexer offsets.
    bom: Offset,
    /// Grammar field classifier.
    fields: &'ast F,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Shared lexical scope service factory.
    scope_factory: &'ast B,
    /// Lazily materialized bitset of lexical token kinds present in the file.
    token_kinds: OnceCell<KindMask>,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily resolved scope-aware qualified names keyed by `QualifiedSpanKey`.
    qualified: OnceCell<FxHashMap<QualifiedSpanKey, QualifiedText>>,
    /// Lazily resolved intra-file lexical scope table and O(1) declaration anchor kinds.
    bindings: OnceCell<RaBindings<'ast, S>>,
}

impl<'ast, I, F, B, S> From<RaTreeInput<'ast, I, F, B>>
    for SyntaxTreeRaTreeService<'ast, I, F, B, S>
{
    #[inline]
    fn from(input: RaTreeInput<'ast, I, F, B>) -> Self {
        Self {
            root: input.root,
            source: input.source,
            bom: input.bom,
            fields: input.fields,
            instruments: input.instruments,
            scope_factory: input.scope_factory,
            token_kinds: OnceCell::new(),
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings: OnceCell::new(),
        }
    }
}

impl<'ast, I, F, B, S> SyntaxTreeRaTreeService<'ast, I, F, B, S>
where
    I: Instruments,
    F: FieldsServicePort,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    /// Extract the full `NodeOperator` for operator-bearing productions in O(k) direct children.
    fn operator_at(
        &self,
        green: GreenView<'_>,
        start: Offset,
        raw: SyntaxKind,
        kind: Kind,
    ) -> NodeOperator {
        if schemas::is_operator_parent(raw) == Flag::Lowered {
            return NodeOperator::Absent;
        }
        for tok in walk_helpers::direct_tokens(green, start) {
            if !tok.raw.is_trivia() && self.fields.token_role(kind, tok.kind) == Field::Op {
                return walk_open::present_operator(&tok, self.fields.field_bits(Field::Op));
            }
        }
        NodeOperator::Absent
    }

    /// Extract the operator token tag for operator-bearing productions.
    #[inline]
    fn node_tag(&self, green: GreenView<'_>, raw: SyntaxKind, kind: Kind) -> OperatorTag {
        match self.operator_at(green, Offset::from(0_u32), raw, kind) {
            NodeOperator::Present { kind: tok, .. } => OperatorTag::Kind(tok),
            NodeOperator::Absent => OperatorTag::Absent,
        }
    }

    /// Construct a `ChildVisit` for a visited child during zero-copy preorder walk.
    #[inline]
    fn build_child_visit(&self, input: ChildVisitInput<'ast>) -> ChildVisit<'ast> {
        let field = self.fields.role(
            input.parent_kind,
            input.child_kind,
            traversal::sibling_context(input.shape, input.ordinal, input.prior, input.trees),
        );
        let tag = self.node_tag(input.green, input.raw_child, input.child_kind);
        walk_open::assemble_child_visit(input, field, tag)
    }

    /// Append direct child productions of `parent`, optionally filtering by `wanted` field code.
    fn push_children_filtered(
        &self,
        parent: RaNode<'ast>,
        wanted: RaFieldFilter,
        out: &mut Vec<RaNode<'ast>>,
    ) {
        let parent_kind = schemas::kind_of(schemas::raw_kind(parent.green.0.kind().0));
        for child in walk_helpers::direct_child_nodes(parent, self.bom) {
            let field = self
                .fields
                .role(parent_kind, child.child_kind, child.sibling_ctx);
            if walk_helpers::field_filter_accepts(wanted, field) == Flag::Raised {
                out.push(walk_open::child_to_node(child, field));
            }
        }
    }

    /// Lazily construct or borrow the shared lexical scope table and declaration anchor kinds.
    fn ensure_bindings(&self) -> &RaBindings<'ast, S> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(RaTreePoint::Bindings.into(), || {
                let root = self.root();
                let mut scope = (self.scope_factory)(
                    self.instruments.clone(),
                    traversal::node_span(root, self.bom),
                );
                let events = bindings::collect_binding_events(self.root, self.bom);
                let mut anchor_kinds = FxHashMap::with_hasher(FxBuildHasher);
                let recorded_spans = bindings::collect_recorded_spans(&events);
                for event in events {
                    match event {
                        BindingEvent::PushScope(span) => {
                            let prev = scope.current_scope();
                            let pushed = scope.push_scope(span);
                            debug_assert!(pushed != prev, "pushed scope must differ from parent");
                        }
                        BindingEvent::PopScope => {
                            let prev = scope.current_scope();
                            let restored = scope.pop_scope();
                            debug_assert!(restored != prev || prev.0 == 0_usize);
                        }
                        BindingEvent::Declare {
                            decl_span,
                            node_span,
                            anchor_kind,
                            name,
                            kind,
                        } => {
                            if let DeclOutcome::Primary(_) =
                                scope.declare(bindings::decl_spec(name, kind, decl_span, node_span))
                            {
                                anchor_kinds.extend([(node_span, anchor_kind)]);
                            }
                        }
                        BindingEvent::RecordRef { name, span, access } => {
                            match scope.record_ref(bindings::ref_spec(name, span, access)) {
                                SymbolResolution::Symbol(_)
                                | SymbolResolution::Builtin
                                | SymbolResolution::Unbound => {}
                            }
                        }
                        BindingEvent::RecordNodeScope(span) => scope.record_node_scope(span),
                    }
                }
                let mut index = bindings::empty_index();
                if !recorded_spans.is_empty() {
                    let mut stack = vec![root];
                    while let Some(node) = stack.pop() {
                        let span = traversal::node_span(node, self.bom);
                        if bindings::span_contains_recorded(&recorded_spans, span) == Flag::Lowered
                        {
                            continue;
                        }
                        if bindings::span_is_recorded(&recorded_spans, span) == Flag::Raised
                            && scope.query(span, SyntaxProperty::BindingAccess)
                                != SyntaxValue::Absent
                        {
                            let is_shadowed = bindings::is_shadowed_anchor(
                                scope.semantic_anchor(walk_open::anchor_query(
                                    span,
                                    SemanticEdge::Shadowed,
                                )),
                                &anchor_kinds,
                            );
                            bindings::record_binding_node(
                                &mut index,
                                node,
                                BindingNodeFacts {
                                    reads: scope.query(span, SyntaxProperty::BindingReads),
                                    writes: scope.query(span, SyntaxProperty::BindingWrites),
                                    state: scope.query(span, SyntaxProperty::BindingState),
                                    is_shadowed,
                                },
                            );
                        }
                        let base = TrailBase(stack.len());
                        self.children(node, &mut stack);
                        walk_open::reverse_tail(&mut stack, base);
                    }
                }
                RaBindings {
                    scope,
                    anchor_kinds,
                    index,
                }
            })
        })
    }

    /// Resolve a `SemanticEdge` for `node` and locate its anchor node with optional ancestor trail.
    fn locate_semantic_edge(
        &self,
        node: RaNode<'ast>,
        edge: SemanticEdge,
        mut trail: AnchorTrail<'_, 'ast>,
    ) -> NodeLookup<RaNode<'ast>> {
        let span = traversal::node_span(node, self.bom);
        let table = self.ensure_bindings();
        let anchor = table
            .scope
            .semantic_anchor(walk_open::anchor_query(span, edge));
        let AnchorTarget::Found {
            span: target_span,
            kind: target_kind,
        } = walk_helpers::resolve_anchor_target(node, span, edge, anchor, &table.anchor_kinds)
        else {
            return NodeLookup::Absent;
        };
        let base = walk_open::trail_base(&trail);
        let mut cur = self.root();
        let mut kids = Vec::new();
        loop {
            if walk_open::is_anchor_match(cur, self.bom, target_span, target_kind) == Flag::Raised {
                return NodeLookup::Found(cur);
            }
            kids.clear();
            self.push_children_filtered(cur, RaFieldFilter::All, &mut kids);
            match walk_helpers::locate_anchor_step(
                cur,
                &kids,
                self.bom,
                target_span,
                base,
                &mut trail,
            ) {
                LocateStep::Descend(child) => cur = child,
                LocateStep::Missing => return NodeLookup::Absent,
            }
        }
    }
}

/// Bound preorder traversal session pairing a `SyntaxTreeRaTreeService` with one engine visitor.
pub(super) struct RaPreorderWalkService<'a, T, V> {
    /// Borrowed rust-analyzer syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for RaPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, F, B, S, V> PreorderWalkServicePort
    for RaPreorderWalkService<'_, SyntaxTreeRaTreeService<'ast, I, F, B, S>, V>
where
    I: Instruments,
    F: FieldsServicePort,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
    V: PreorderVisitorServicePort<RaNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let meta = walk_helpers::root_walk_meta(root, self.tree.bom);
        let mut stack = RaWalkStack::new(StructuralDepth(0_usize));
        let root_leave = match self.visitor.interest(meta.bits) {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => FrameLeave::None,
            interest @ (NodeInterest::AncestorsOnly | NodeInterest::Visit) => {
                let dec = if interest == NodeInterest::AncestorsOnly {
                    self.visitor.enter_ancestor(root, meta.bits)?
                } else {
                    self.visitor.enter(root, self.tree.node(root))?
                };
                match stack.apply_decision(dec, root) {
                    DecisionOutcome::Descend(leave) => leave,
                    DecisionOutcome::Skip => return Ok(()),
                }
            }
        };
        stack.push_root_frame(
            root.green,
            &meta,
            schemas::green_children(root.green),
            root_leave,
        );
        loop {
            match stack.next_event() {
                RaWalkEvent::Done => break,
                RaWalkEvent::Leave(node) => self.visitor.leave(node),
                RaWalkEvent::Child { input, cursor } => {
                    let interest = if stack.in_structural_only() == Flag::Raised {
                        self.visitor.structural_interest(input.kind_bits)
                    } else {
                        self.visitor.interest(input.kind_bits)
                    };
                    let next_leave =
                        match walk_open::classify_child_action(interest, input.raw_child) {
                            ChildAction::Skip => continue,
                            ChildAction::DescendOnly => FrameLeave::None,
                            ChildAction::EnterAncestor => {
                                let node = walk_open::ancestor_node(&input);
                                let dec = self.visitor.enter_ancestor(node, input.kind_bits)?;
                                match stack.apply_decision(dec, node) {
                                    DecisionOutcome::Descend(leave) => leave,
                                    DecisionOutcome::Skip => continue,
                                }
                            }
                            ChildAction::VisitLeaf => {
                                let visit = self.tree.build_child_visit(input);
                                self.visitor.visit_leaf(visit.node, visit.facts)?;
                                continue;
                            }
                            ChildAction::EnterBranch => {
                                let visit = self.tree.build_child_visit(input);
                                let dec = self.visitor.enter(visit.node, visit.facts)?;
                                match stack.apply_decision(dec, visit.node) {
                                    DecisionOutcome::Descend(leave) => leave,
                                    DecisionOutcome::Skip => continue,
                                }
                            }
                        };
                    let kids = schemas::green_children(input.green);
                    stack.push_child_frame(&input, cursor, kids, next_leave);
                }
            }
        }
        Ok(())
    }
}

impl<'ast, I, F, B, S> SyntaxTreeServicePort for SyntaxTreeRaTreeService<'ast, I, F, B, S>
where
    I: Instruments,
    F: FieldsServicePort,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Node = RaNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = RaPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        walk_open::root_node(self.root)
    }
    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        let raw = schemas::raw_kind(node.green.0.kind().0);
        let kind = schemas::kind_of(raw);
        let tag = self.node_tag(node.green, raw, kind);
        walk_open::build_node_facts(node, self.bom, kind, tag)
    }
    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        match walk_helpers::fast_fact_bytes(self.root, self.bom, &self.qualified, node, property) {
            FastFactBytes::Borrowed(t) => {
                return Ok(SyntaxFactBytes::Borrowed(t.0.as_bytes().into()));
            }
            FastFactBytes::Owned(text) => return Ok(SyntaxFactBytes::from(text.0.as_ref())),
            FastFactBytes::Absent => return Ok(SyntaxFactBytes::Absent),
            FastFactBytes::QueryFact => {}
        }
        Ok(walk_open::syntax_value_fact_bytes(
            self.fact(node, property)?,
        ))
    }
    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::is_leaf_kind(schemas::raw_kind(node.green.0.kind().0))
    }
    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        node.sib_edges
    }
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let raw = schemas::raw_kind(node.green.0.kind().0);
        self.operator_at(
            node.green,
            traversal::child_cursor(node, self.bom),
            raw,
            schemas::kind_of(raw),
        )
    }
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        self.push_children_filtered(node, RaFieldFilter::All, out);
    }
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let mut matched = Vec::new();
        self.push_children_filtered(node, RaFieldFilter::Only(field), &mut matched);
        walk_open::single_field_child(&matched)
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        self.push_children_filtered(node, RaFieldFilter::Only(field), out);
    }
    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let parent_kind = schemas::kind_of(schemas::raw_kind(node.green.0.kind().0));
        for tok in walk_helpers::direct_tokens(node.green, traversal::child_cursor(node, self.bom))
        {
            if walk_open::token_selected(selection, &tok) == Flag::Raised {
                let field = if tok.significance == TokenSignificance::Trivia {
                    FieldCode::NO_FIELD
                } else {
                    self.fields
                        .field_bits(self.fields.token_role(parent_kind, tok.kind))
                };
                out.push(walk_open::build_syntax_token(&tok, field));
            }
        }
    }
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if traversal::is_binding_property(property) == Flag::Raised {
            return Ok(self
                .ensure_bindings()
                .scope
                .query(traversal::node_span(node, self.bom), property));
        }
        walk_open::dispatch_non_binding_fact(self.root, self.bom, &self.qualified, node, property)
    }
    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        walk_open::checked_token_fact(self.source, owner, self.bom, token, property)
    }
    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }
    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        if span.start > span.end {
            out.clear();
            return;
        }
        let (mut stack, mut children) = (vec![node], Vec::new());
        while let Some(cur) = stack.pop() {
            self.tokens(cur, selection, out);
            if self.is_leaf(cur) == Flag::Lowered {
                children.clear();
                self.children(cur, &mut children);
                stack.extend(children.iter().rev().copied());
            }
        }
    }
    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let z = Offset::from(0_u32);
        self.span_tokens(self.root(), ByteSpan { start: z, end: z }, selection, out);
    }
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        (*self
            .token_kinds
            .get_or_init(|| traversal::collect_token_kinds(self.root)))[kind]
    }
    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(RaTreePoint::Comments.into(), || {
                comments::collect_comments(self.root, self.bom)
            })
        })
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        self.locate_semantic_edge(node, edge, AnchorTrail::Ignore)
    }
    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        self.locate_semantic_edge(node, edge, AnchorTrail::Collect(ancestors))
    }
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.locate_semantic_edge(node, edge, AnchorTrail::Ignore) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>) {
        self.instruments
            .measure(RaTreePoint::Directives.into(), || {
                directives::collect_scoped_directives(self.root, self.bom, out)
            });
    }
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Supported(self.ensure_bindings().index.summary)
    }
    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        bindings::binding_nodes(&self.ensure_bindings().index, filter, out);
    }
    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let (NodePosition::Root | NodePosition::Child) = entry.position;
        Err(WalkError::Unsupported)
    }
}
