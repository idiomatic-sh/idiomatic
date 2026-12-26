//! Canonical `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `toml_parser`.

use super::constants::{BOM, WALK_STACK_INIT_CAP};
use super::passes::{facts, parse, path, tokens};
use super::schemas;
use super::types::{
    NodeLink, PathTable, SourceText, TomlNodeId, TomlPoint, TomlTreeArena, TomlTreeInput,
    TomlTreeStorage, TomlViewSpec,
};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind, TomlFileRecognition};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, FlowDemand, KindMask, NodeFacts, NodeInterest, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
    WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty, TokenDemand,
};

/// Internal view-binding contract mapping `TomlTreeSessionService` to its borrowed tree view.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed TOML file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;

    /// Bind one parsed TOML arena into the session's associated `SyntaxTreeServicePort`.
    fn view<'ast>(&self, spec: TomlViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast;
}

/// Canonical TOML syntax-tree outbound adapter backed by `toml_parser`.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeTomlTreeAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I: Instruments> SyntaxTreeTomlTreeAdapter<I> {
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreeTomlTreeAdapter<I> {
    type Storage = TomlTreeStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TomlPoint::Storage.into(), TomlTreeStorage::default)
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TomlTreeSessionService<'a, I, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable storage.
pub(super) struct TomlTreeSessionService<'a, I, C> {
    /// Owning adapter carrying instruments.
    adapter: &'a SyntaxTreeTomlTreeAdapter<I>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local scratch storage.
    storage: &'a mut TomlTreeStorage,
}

impl<'a, I, C>
    From<(
        &'a SyntaxTreeTomlTreeAdapter<I>,
        &'a mut C,
        &'a mut TomlTreeStorage,
    )> for TomlTreeSessionService<'a, I, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeTomlTreeAdapter<I>,
            &'a mut C,
            &'a mut TomlTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

impl<'a, I, C> SyntaxTreeViewServicePort<'a> for TomlTreeSessionService<'a, I, C>
where
    I: Instruments,
{
    type View<'ast>
        = TomlTreeReader<'ast, I>
    where
        'a: 'ast;

    fn view<'ast>(&self, spec: TomlViewSpec<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(TomlTreeInput {
            arena: spec.arena,
            source: spec.source,
            bom: spec.bom,
            demand: spec.demand,
            token_kinds: spec.token_kinds,
            instruments: &self.adapter.instruments,
        })
    }
}

impl<I, C> SyntaxTreeSessionServicePort for TomlTreeSessionService<'_, I, C>
where
    I: Instruments,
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
        if TomlFileRecognition::from(file) == TomlFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let bytes = <&[u8]>::from(source);
        let source_len = u32::try_from(bytes.len()).map_or(Offset::from(u32::MAX), Offset::from);
        let Ok(full_text) = str::from_utf8(bytes) else {
            return Err(WalkError::Rejected);
        };
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let bom_len = u32::try_from(full_text.len().saturating_sub(body_text.len()))
            .unwrap_or(u32::MAX);
        let bom = Offset::from(bom_len);

        schemas::reset_storage(self.storage);
        let token_kinds = self.adapter.instruments.measure(TomlPoint::Parse.into(), || {
            parse::parse_into_storage(
                SourceText(body_text),
                bom,
                source_len,
                demand,
                self.storage,
            )
        });
        if !self.storage.errors.is_empty() {
            for &span in &self.storage.errors {
                self.consumer.syntax_diagnostic(span);
            }
            schemas::reset_storage(self.storage);
            return Err(WalkError::Rejected);
        }

        let walk_result = {
            let view = self.view(TomlViewSpec {
                arena: &self.storage.arena,
                source: SourceText(body_text),
                bom,
                demand,
                token_kinds,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        schemas::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only `SyntaxTreeServicePort` view over one parsed `TomlTreeArena`.
pub(super) struct TomlTreeReader<'ast, I> {
    /// Borrowed flat TOML AST arena for this file.
    arena: &'ast TomlTreeArena,
    /// Borrowed UTF-8 source text (after optional BOM).
    source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Caller's lexical token demand.
    demand: TokenDemand,
    /// Exact bitset of lexical token kinds when `demand == WithTokens`.
    token_kinds: KindMask,
    /// Worker instrumentation kit.
    instruments: &'ast I,
    /// Lazily materialized TOML `#` comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily materialized canonical dotted `QualifiedName` path table.
    paths: OnceCell<PathTable>,
}

impl<'ast, I> From<TomlTreeInput<'ast, I>> for TomlTreeReader<'ast, I> {
    fn from(input: TomlTreeInput<'ast, I>) -> Self {
        Self {
            arena: input.arena,
            source: input.source,
            bom: input.bom,
            demand: input.demand,
            token_kinds: input.token_kinds,
            instruments: input.instruments,
            comments: OnceCell::new(),
            paths: OnceCell::new(),
        }
    }
}

/// Preorder traversal frame for `TomlPreorderWalkService`.
enum TomlWalkFrame {
    /// Enter or visit `TomlNodeId`.
    Enter(TomlNodeId),
    /// Leave `TomlNodeId` after all descendants finish.
    Leave(TomlNodeId),
}

/// Bound preorder traversal session pairing `TomlTreeReader` with one engine visitor.
pub(crate) struct TomlPreorderWalkService<'a, T, V> {
    /// Borrowed TOML syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TomlPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, V> PreorderWalkServicePort for TomlPreorderWalkService<'_, TomlTreeReader<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<TomlNodeId>,
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        let mut kids = Vec::with_capacity(16_usize);
        stack.push(TomlWalkFrame::Enter(self.tree.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                TomlWalkFrame::Leave(node_id) => self.visitor.leave(node_id),
                TomlWalkFrame::Enter(node_id) => {
                    let Some(ast_node) = self
                        .tree
                        .arena
                        .nodes
                        .get(usize::try_from(node_id.0).unwrap_or(0_usize))
                    else {
                        continue;
                    };
                    let kind = syntax_types::kind_bits(Kind::Node(ast_node.kind));
                    let leaf = schemas::is_leaf_kind(ast_node.kind);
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
                        NodeInterest::Visit if leaf == Flag::Raised => {
                            self.visitor.visit_leaf(node_id, self.tree.node(node_id))?;
                            Flag::Lowered
                        }
                        NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                            let node_facts = self.tree.node(node_id);
                            if self.visitor.enter(node_id, node_facts)? == WalkDecision::Descend {
                                stack.push(TomlWalkFrame::Leave(node_id));
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.clear();
                        self.tree.children(node_id, &mut kids);
                        for &child in kids.iter().rev() {
                            stack.push(TomlWalkFrame::Enter(child));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

impl<I: Instruments> SyntaxTreeServicePort for TomlTreeReader<'_, I> {
    type Node = TomlNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TomlPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        TomlNodeId(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        if let Some(ast_node) = self
            .arena
            .nodes
            .get(usize::try_from(node.0).unwrap_or(0_usize))
        {
            NodeFacts {
                kind: syntax_types::kind_bits(Kind::Node(ast_node.kind)),
                field: FieldCode::from(ast_node.field),
                tag: OperatorTag::Absent,
                span: ast_node.span,
            }
        } else {
            NodeFacts {
                kind: syntax_types::kind_bits(Kind::Node(Node::Document)),
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(0_u32),
                },
            }
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        self.arena
            .nodes
            .get(usize::try_from(node.0).unwrap_or(0_usize))
            .map_or(Flag::Raised, |ast| schemas::is_leaf_kind(ast.kind))
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        self.arena
            .nodes
            .get(usize::try_from(node.0).unwrap_or(0_usize))
            .map_or(SiblingEdges::Neither, |ast| schemas::sibling_edges_of(*ast))
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let TomlNodeId(_) = node;
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let Some(parent) = self
            .arena
            .nodes
            .get(usize::try_from(node.0).unwrap_or(0_usize))
        else {
            return;
        };
        let mut cursor = parent.first_child;
        while let NodeLink::Node(child_id) = cursor {
            out.push(child_id);
            cursor = self
                .arena
                .nodes
                .get(usize::try_from(child_id.0).unwrap_or(0_usize))
                .map_or(NodeLink::Absent, |child| child.next_sibling);
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if let FieldChild::Single(child) = self.field_child(node, field) {
            out.push(child);
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let Some(ast) = self
            .arena
            .nodes
            .get(usize::try_from(node.0).unwrap_or(0_usize))
        else {
            return FieldChild::Absent;
        };
        let key_code = FieldCode::from(Field::Key);
        let value_code = FieldCode::from(Field::Value);
        if field == key_code {
            match ast.key_child {
                NodeLink::Node(child) => FieldChild::Single(child),
                NodeLink::Absent => FieldChild::Absent,
            }
        } else if field == value_code {
            match ast.value_child {
                NodeLink::Node(child) => FieldChild::Single(child),
                NodeLink::Absent => FieldChild::Absent,
            }
        } else {
            FieldChild::Absent
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        tokens::direct_tokens(self.arena, node, selection, out);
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
            | SyntaxProperty::ExpressionPure => Ok(facts::node_local_fact(
                self.arena,
                node,
                self.source,
                self.bom,
                property,
            )
            .unwrap_or(SyntaxValue::Absent)),
            SyntaxProperty::QualifiedName => {
                let table = self.paths.get_or_init(|| {
                    self.instruments
                        .measure(TomlPoint::Paths.into(), || path::collect_paths(self.arena))
                });
                let idx = usize::try_from(node.0).unwrap_or(0_usize);
                Ok(table
                    .by_id
                    .get(idx)
                    .map_or(SyntaxValue::Absent, |text| SyntaxValue::Text(text.as_ref().into())))
            }
            SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericExact
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::ScopeId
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
        let owner_span = self.node(owner).span;
        if token.span.start < owner_span.start || token.span.end > owner_span.end {
            return Ok(SyntaxValue::Absent);
        }
        if property == SyntaxProperty::StaticName {
            let text = schemas::raw_source_slice(self.source, token.span, self.bom);
            Ok(SyntaxValue::Text(text.into()))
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
            self.instruments.measure(TomlPoint::Comments.into(), || {
                tokens::collect_comments(self.source, self.bom)
            })
        })
    }

    #[inline]
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    #[inline]
    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let TomlNodeId(_) = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        track_ancestors: Flag,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let TomlNodeId(_) = node;
        ancestors.clear();
        match (edge, track_ancestors) {
            (SemanticEdge::Declaration | SemanticEdge::Shadowed, Flag::Raised | Flag::Lowered) => {
                NodeLookup::Absent
            }
        }
    }
}
