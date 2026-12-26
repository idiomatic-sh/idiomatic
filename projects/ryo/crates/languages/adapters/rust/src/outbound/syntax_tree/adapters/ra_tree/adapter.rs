//! Zero-copy `SyntaxTreeServicePort` implementation over `ra_ap_syntax::GreenNode`.

use super::passes::traversal::{
    ChildVisit, ChildVisitInput, GreenBuildOutcome, RaTreePoint, RepairedInput, WalkFrameMeta,
};
use super::passes::{bindings, comments, directives, literals, traversal};
use super::schemas;
use super::types::{
    FrameLeave, GreenView, NodePosition, PreparedView, QualifiedSpanKey, QualifiedText, RaBindings,
    RaFieldFilter, RaNode, RaTreeInput, RaTreeStorage,
};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::labels::types::{Field, Precedence};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Directive, Kind, LexemeText};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use core::marker::PhantomData;
use ra_ap_parser::{LexedStr, TopEntryPoint};
use ra_ap_syntax::{Edition, NodeOrToken, SyntaxKind};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{AnchorSpan, SemanticAnchorQuery};
use ryo_language::walk::concepts::syntax_stream::schema::{
    FlowRegion, RawComment, ScopedAnnotation, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, FlowDemand, KindMask, NodeFacts, NodeInterest, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
    TokenSignificance, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, ChildOrdinal, Count, FieldCode, Flag, Instruments, KindBits, NameText, Offset,
    SyntaxAcceptance, SyntaxProperty, TokenDemand,
};
use std::collections::HashMap;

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
pub(super) struct SyntaxTreeRaTreeAdapter<I, F, B, S> {
    /// Measuring kit injected at link time.
    instruments: I,
    /// Grammar field-role classifier injected by the provider.
    fields: F,
    /// Shared zero-sized factory producing per-file `LexicalScopeServicePort` instances.
    scope_factory: B,
    /// Concrete per-file `LexicalScopeServicePort` type marker.
    scope_type: PhantomData<fn() -> S>,
}

impl<I, F, B, S> Clone for SyntaxTreeRaTreeAdapter<I, F, B, S>
where
    I: Clone,
    F: Clone,
    B: Clone,
{
    fn clone(&self) -> Self {
        Self {
            instruments: self.instruments.clone(),
            fields: self.fields.clone(),
            scope_factory: self.scope_factory.clone(),
            scope_type: PhantomData,
        }
    }
}

impl<I: Instruments, F, B, S> SyntaxTreeRaTreeAdapter<I, F, B, S> {
    /// Bind the adapter to the provider's instruments, field classifier, and lexical scope factory.
    pub(super) const fn new(instruments: I, fields: F, scope_factory: B) -> Self {
        Self {
            instruments,
            fields,
            scope_factory,
            scope_type: PhantomData,
        }
    }
}

impl<I, F, B, S> SyntaxTreeOutboundPort for SyntaxTreeRaTreeAdapter<I, F, B, S>
where
    I: Instruments,
    F: FieldsServicePort + Send + Sync + 'static,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
    S: LexicalScopeServicePort + 'static,
{
    type Storage = RaTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SyntaxTreeRaTreeReader<'a, I, F, B, S, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(RaTreePoint::Storage.into(), RaTreeStorage::default)
    }

    fn directives(
        &self,
        source: ByteSlice<'_>,
        annotations: &[ScopedAnnotation],
        facts: &mut Vec<Directive>,
    ) {
        self.instruments
            .measure(RaTreePoint::Directives.into(), || {
                directives::directives(source, annotations, facts);
            });
    }
}

/// Bound per-worker session lending one borrowed `SyntaxTreeRaTreeService` per file.
pub(super) struct SyntaxTreeRaTreeReader<'a, I, F, B, S, C> {
    /// Owning adapter with instruments, field classifier, and scope factory.
    adapter: &'a SyntaxTreeRaTreeAdapter<I, F, B, S>,
    /// Downstream engine consumer.
    consumer: &'a mut C,
    /// Worker-local reusable storage.
    storage: &'a mut RaTreeStorage,
}

impl<'a, I, F, B, S, C> SyntaxTreeViewServicePort<'a> for SyntaxTreeRaTreeReader<'a, I, F, B, S, C>
where
    I: Instruments,
    F: FieldsServicePort,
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
            demand: view.demand,
            fields: &self.adapter.fields,
            instruments: &self.adapter.instruments,
            scope_factory: &self.adapter.scope_factory,
            token_kinds: view.token_kinds,
        })
    }
}

impl<'a, I, F, B, S, C>
    From<(&'a SyntaxTreeRaTreeAdapter<I, F, B, S>, &'a mut C, &'a mut RaTreeStorage)>
    for SyntaxTreeRaTreeReader<'a, I, F, B, S, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeRaTreeAdapter<I, F, B, S>,
            &'a mut C,
            &'a mut RaTreeStorage,
        ),
    ) -> Self {
        Self { adapter, consumer, storage }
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
    /// Whether the consumer requested lexical tokens for this file.
    demand: TokenDemand,
    /// Grammar field classifier.
    fields: &'ast F,
    /// Exclusive measurement kit.
    instruments: &'ast I,
    /// Shared lexical scope service factory.
    scope_factory: &'ast B,
    /// Exact bitset of lexical token kinds observed while building the green tree.
    token_kinds: KindMask,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily resolved scope-aware qualified names keyed by `QualifiedSpanKey`.
    qualified: OnceCell<HashMap<QualifiedSpanKey, QualifiedText>>,
    /// Lazily resolved intra-file lexical scope table and O(1) declaration anchor kinds.
    bindings: OnceCell<RaBindings<S>>,
}

impl<'ast, I, F, B, S> From<RaTreeInput<'ast, I, F, B>> for SyntaxTreeRaTreeService<'ast, I, F, B, S> {
    #[inline]
    fn from(input: RaTreeInput<'ast, I, F, B>) -> Self {
        Self {
            root: input.root,
            source: input.source,
            bom: input.bom,
            demand: input.demand,
            fields: input.fields,
            instruments: input.instruments,
            scope_factory: input.scope_factory,
            token_kinds: input.token_kinds,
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
        let mut cursor = u32::from(start);
        for child in green.0.children() {
            let len = u32::from(child.text_len());
            if let NodeOrToken::Token(tok) = child {
                let raw_tok = schemas::raw_kind(tok.kind().0);
                let tok_kind = schemas::kind_of(raw_tok);
                if !raw_tok.is_trivia() && self.fields.token_role(kind, tok_kind) == Field::Op {
                    return NodeOperator::Present {
                        kind: syntax_types::kind_bits(tok_kind),
                        field: self.fields.field_bits(Field::Op),
                        span: ByteSpan {
                            start: Offset::from(cursor),
                            end: Offset::from(cursor.saturating_add(len)),
                        },
                    };
                }
            }
            cursor = cursor.saturating_add(len);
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
        ChildVisit {
            node: RaNode {
                green: input.green,
                start: input.span.start,
                field,
                ordinal: input.ordinal,
                position: NodePosition::Child,
                sib_edges: input.sib_edges,
            },
            facts: NodeFacts {
                kind: input.kind_bits,
                field,
                tag: self.node_tag(input.green, input.raw_child, input.child_kind),
                span: input.span,
            },
        }
    }

    /// Append direct child productions of `parent`, optionally filtering by `wanted` field code.
    fn push_children_filtered(
        &self,
        parent: RaNode<'ast>,
        wanted: RaFieldFilter,
        out: &mut Vec<RaNode<'ast>>,
    ) {
        let raw_parent = schemas::raw_kind(parent.green.0.kind().0);
        let parent_kind = schemas::kind_of(raw_parent);
        let shape = traversal::parent_shape(parent.green, raw_parent);
        let mut cursor = u32::from(traversal::child_cursor(parent, self.bom));
        let mut node_index = 0_u32;
        let mut prior = Precedence::Alone;
        let mut trees = Precedence::Alone;
        let total_green = Count::from(parent.green.0.children().len());

        for (green_idx, child) in parent.green.0.children().enumerate() {
            let child_len = u32::from(child.text_len());
            if let NodeOrToken::Node(green) = child {
                let child_kind = schemas::kind_of(schemas::raw_kind(green.kind().0));
                let ordinal = ChildOrdinal::from(node_index);
                let field = self.fields.role(
                    parent_kind,
                    child_kind,
                    traversal::sibling_context(shape, ordinal, prior, trees),
                );
                let accepted = match wanted {
                    RaFieldFilter::All => Flag::Raised,
                    RaFieldFilter::Only(target) if field == target => Flag::Raised,
                    RaFieldFilter::Only(_) => Flag::Lowered,
                };
                if accepted == Flag::Raised {
                    out.push(RaNode {
                        green: GreenView(green),
                        start: Offset::from(cursor),
                        field,
                        ordinal,
                        position: NodePosition::Child,
                        sib_edges: traversal::sibling_edges_for(Count::from(green_idx), total_green),
                    });
                }
                node_index += 1;
                if child_kind != Kind::Node(Node::Attr) {
                    prior = Precedence::Preceded;
                }
                if child_kind == Kind::Node(Node::TokenTree) {
                    trees = Precedence::Preceded;
                }
            }
            cursor = cursor.saturating_add(child_len);
        }
    }

    /// Lazily construct or borrow the shared lexical scope table and declaration anchor kinds.
    fn ensure_bindings(&self) -> &RaBindings<S> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(RaTreePoint::Bindings.into(), || {
                let root_span = traversal::node_span(self.root(), self.bom);
                let scope = (self.scope_factory)(self.instruments.clone(), root_span);
                bindings::collect_bindings(scope, self.root, self.bom)
            })
        })
    }

    /// Locate a declaration anchor `RaNode` by `(target_span, target_kind)` in O(depth),
    /// appending root-to-parent ancestors when `track_ancestors == Flag::Raised`.
    fn locate_anchor(
        &self,
        target_span: ByteSpan,
        target_kind: SyntaxKind,
        track_ancestors: Flag,
        ancestors: &mut Vec<RaNode<'ast>>,
    ) -> NodeLookup<RaNode<'ast>> {
        let base = ancestors.len();
        let mut cur = self.root();
        let mut kids = Vec::new();
        loop {
            if traversal::node_span(cur, self.bom) == target_span
                && schemas::raw_kind(cur.green.0.kind().0) == target_kind
            {
                return NodeLookup::Found(cur);
            }
            kids.clear();
            self.push_children_filtered(cur, RaFieldFilter::All, &mut kids);
            let Some(&child) = kids.iter().find(|&&cand| {
                let span = traversal::node_span(cand, self.bom);
                span.start <= target_span.start && target_span.end <= span.end
            }) else {
                if track_ancestors == Flag::Raised {
                    ancestors.truncate(base);
                }
                return NodeLookup::Absent;
            };
            if track_ancestors == Flag::Raised {
                ancestors.push(cur);
            }
            cur = child;
        }
    }
}

/// Bound preorder traversal session pairing a `SyntaxTreeRaTreeService` with one engine visitor.
pub(crate) struct RaPreorderWalkService<'a, T, V> {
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
        let raw_root = schemas::raw_kind(root.green.0.kind().0);
        let root_kind = schemas::kind_of(raw_root);
        let root_leave = match self.visitor.interest(syntax_types::kind_bits(root_kind)) {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => FrameLeave::None,
            NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                if self.visitor.enter(root, self.tree.node(root))? != WalkDecision::Descend {
                    return Ok(());
                }
                FrameLeave::Leave(root)
            }
        };
        let mut stack = Vec::with_capacity(32);
        let root_kids = root.green.0.children();
        let root_meta = WalkFrameMeta::enter(
            root.green,
            raw_root,
            root_kind,
            traversal::child_cursor(root, self.tree.bom),
            Count::from(root_kids.len()),
            root_leave,
        );
        stack.push((root_kids, root_meta));
        while let Some((iter, meta)) = stack.last_mut() {
            let Some(child) = iter.next() else {
                if let Some((_, popped)) = stack.pop()
                    && let FrameLeave::Leave(node) = popped.into_leave()
                {
                    self.visitor.leave(node);
                }
                continue;
            };
            let child_len = Offset::from(u32::from(child.text_len()));
            let position = meta.advance_child(child_len);
            let NodeOrToken::Node(green) = child else {
                continue;
            };
            let input = meta.next_child_input(GreenView(green), position, child_len);
            let leaf = schemas::is_leaf_kind(input.raw_child);
            let interest = self.visitor.interest(input.kind_bits);
            if interest == NodeInterest::SkipSubtree
                || (leaf == Flag::Raised
                    && matches!(
                        interest,
                        NodeInterest::DescendOnly | NodeInterest::AncestorsOnly
                    ))
            {
                continue;
            }
            let next_leave = if interest == NodeInterest::DescendOnly {
                FrameLeave::None
            } else {
                let visit = self.tree.build_child_visit(input);
                if leaf == Flag::Raised {
                    self.visitor.visit_leaf(visit.node, visit.facts)?;
                    continue;
                } else if self.visitor.enter(visit.node, visit.facts)? == WalkDecision::Descend {
                    FrameLeave::Leave(visit.node)
                } else {
                    continue;
                }
            };
            let kids = green.children();
            let next_meta = WalkFrameMeta::enter(
                input.green,
                input.raw_child,
                input.child_kind,
                position.cursor(),
                Count::from(kids.len()),
                next_leave,
            );
            stack.push((kids, next_meta));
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
        RaNode {
            green: self.root,
            start: Offset::from(0),
            field: FieldCode::NO_FIELD,
            ordinal: ChildOrdinal::from(0_u32),
            position: NodePosition::Root,
            sib_edges: SiblingEdges::Neither,
        }
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        let raw = schemas::raw_kind(node.green.0.kind().0);
        let kind = schemas::kind_of(raw);
        NodeFacts {
            kind: syntax_types::kind_bits(kind),
            field: node.field,
            tag: self.node_tag(node.green, raw, kind),
            span: traversal::node_span(node, self.bom),
        }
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
        let start = traversal::child_cursor(node, self.bom);
        self.operator_at(node.green, start, raw, schemas::kind_of(raw))
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        self.push_children_filtered(node, RaFieldFilter::All, out);
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let mut matched = Vec::new();
        self.push_children_filtered(node, RaFieldFilter::Only(field), &mut matched);
        match matched.as_slice() {
            [] => FieldChild::Absent,
            &[single] => FieldChild::Single(single),
            &[_, _, ..] => FieldChild::Multiple,
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        self.push_children_filtered(node, RaFieldFilter::Only(field), out);
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        let parent_kind = schemas::kind_of(schemas::raw_kind(node.green.0.kind().0));
        let mut cursor = u32::from(traversal::child_cursor(node, self.bom));
        for child in node.green.0.children() {
            let len = u32::from(child.text_len());
            if let NodeOrToken::Token(tok) = child {
                let raw_tok = schemas::raw_kind(tok.kind().0);
                let tok_kind = schemas::kind_of(raw_tok);
                let bits = syntax_types::kind_bits(tok_kind);
                if traversal::token_selection_keeps(selection, raw_tok, bits) == Flag::Raised {
                    let (significance, field) = if raw_tok.is_trivia() {
                        (TokenSignificance::Trivia, FieldCode::NO_FIELD)
                    } else {
                        let role = self.fields.token_role(parent_kind, tok_kind);
                        (TokenSignificance::Significant, self.fields.field_bits(role))
                    };
                    out.push(SyntaxToken {
                        kind: bits,
                        field,
                        span: ByteSpan {
                            start: Offset::from(cursor),
                            end: Offset::from(cursor.saturating_add(len)),
                        },
                        significance,
                    });
                }
            }
            cursor = cursor.saturating_add(len);
        }
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::QualifiedName {
            return Ok(traversal::lookup_qualified(self.root, self.bom, &self.qualified, node));
        }
        if traversal::is_binding_property(property) == Flag::Raised {
            let span = traversal::node_span(node, self.bom);
            return Ok(self.ensure_bindings().scope.query(span, property));
        }
        traversal::dispatch_node_fact(node.green, property)
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if token.span.start < owner.start
            || token.span.end > traversal::node_end(owner, self.bom)
        {
            return Ok(SyntaxValue::Absent);
        }
        Ok(literals::token_fact(self.source, token, property))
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
            self.instruments.measure(RaTreePoint::Comments.into(), || {
                comments::collect_comments(self.root, self.bom)
            })
        })
    }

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
        let span = traversal::node_span(node, self.bom);
        let table = self.ensure_bindings();
        let AnchorSpan::Found(target_span) = table
            .scope
            .semantic_anchor(SemanticAnchorQuery { span, edge })
        else {
            return NodeLookup::Absent;
        };
        let Some(&target_kind) = table.anchor_kinds.get(&target_span) else {
            return NodeLookup::Absent;
        };
        if edge == SemanticEdge::Declaration
            && target_span == span
            && schemas::raw_kind(node.green.0.kind().0) == target_kind
        {
            return NodeLookup::Absent;
        }
        self.locate_anchor(target_span, target_kind, track_ancestors, ancestors)
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Kind(syntax_types::kind_bits(Kind::Node(Node::Attr)))
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        match entry.position {
            NodePosition::Root | NodePosition::Child => Err(WalkError::Unsupported),
        }
    }
}

impl<I, F, B, S, C> SyntaxTreeSessionServicePort for SyntaxTreeRaTreeReader<'_, I, F, B, S, C>
where
    I: Instruments,
    F: FieldsServicePort,
    B: Fn(I, ByteSpan) -> S + Clone + Send + Sync + 'static,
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
        if file.0.as_bytes().contains(&0) {
            return Err(WalkError::Library);
        }
        let (repaired_text, bom) = match traversal::prepare_source(source, self.storage)? {
            RepairedInput::RejectedAt(span) => {
                self.consumer.syntax_diagnostic(span);
                traversal::reset_storage(self.storage);
                return Ok(SyntaxAcceptance::Rejected);
            }
            RepairedInput::Borrowed { full, bom } => (full.0, bom),
            RepairedInput::InStorage { bom } => (self.storage.repaired.0.as_str(), bom),
        };
        let text = repaired_text
            .get(usize::try_from(u32::from(bom)).unwrap_or(0)..)
            .unwrap_or(repaired_text);
        let kit = &self.adapter.instruments;
        let lexed = kit.measure(RaTreePoint::Lex.into(), || {
            LexedStr::new(Edition::CURRENT, text)
        });
        let output = kit.measure(RaTreePoint::Parse.into(), || {
            TopEntryPoint::SourceFile.parse(&lexed.to_input(Edition::CURRENT))
        });
        let (parsed, token_kinds) = match kit.measure(RaTreePoint::BuildGreen.into(), || {
            traversal::build_green(&lexed, &output)
        }) {
            GreenBuildOutcome::Incomplete => {
                traversal::reset_storage(self.storage);
                return Err(WalkError::Library);
            }
            GreenBuildOutcome::Rejected => {
                traversal::reset_storage(self.storage);
                return Ok(SyntaxAcceptance::Rejected);
            }
            GreenBuildOutcome::Ready { parsed, token_kinds } => (parsed, token_kinds),
        };
        let root_syntax = parsed.syntax_node();
        drop(parsed);
        let green = root_syntax.green();
        let tree = self.view(PreparedView {
            root: GreenView(green),
            source: LexemeText(repaired_text),
            bom,
            demand,
            token_kinds,
        });
        let walk_result = C::Walk::from((&mut *self.consumer, &tree)).run();
        traversal::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}
