//! Canonical `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `toml_parser`.

use super::constants::{BOM, PROVIDER_IDENTITY, WALK_STACK_INIT_CAP};
use super::passes::path_table::{PathLookup, PathScratch, PathTable};
use super::passes::{facts, parse, path, tokens};
use super::schemas;
use super::types::{
    AstNodeLookup, LazyTomlTokens, NodeLink, SourceText, TomlNodeId, TomlPoint, TomlTextBuf,
    TomlTreeArena, TomlTreeInput, TomlTreeStorage, TomlViewSpec,
};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind, TomlFileRecognition};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    UNSUPPORTED_TOKEN_KIND_MASKS,
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenProbe, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};

/// Internal view-binding contract mapping `TomlTreeSessionService` to its borrowed `SyntaxTreeServicePort`.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed TOML file.
    type View<'v>: SyntaxTreeServicePort
    where
        'a: 'v;

    /// Build a borrowed read-only syntax tree over `spec`.
    fn view<'v>(&self, spec: TomlViewSpec<'v>) -> Self::View<'v>
    where
        'a: 'v;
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
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TomlTreeSessionService<'a, I, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TomlPoint::Storage.into(), || TomlTreeStorage {
                arena: TomlTreeArena {
                    nodes: Vec::new(),
                    decoded_text: TomlTextBuf(String::new()),
                },
                errors: Vec::new(),
                decode_buf: TomlTextBuf(String::new()),
                open_stack: Vec::new(),
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(TomlPoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments
            .measure(TomlPoint::ProviderIdentity.into(), || {
                NameText::from(PROVIDER_IDENTITY)
            })
    }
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
        TreeSessionContext<'a, C, TomlTreeStorage>,
    )> for TomlTreeSessionService<'a, I, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeTomlTreeAdapter<I>,
            TreeSessionContext<'a, C, TomlTreeStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

impl<'a, I: Instruments, C> SyntaxTreeViewServicePort<'a> for TomlTreeSessionService<'a, I, C> {
    type View<'v>
        = TomlTreeService<'v, I>
    where
        'a: 'v;

    fn view<'v>(&self, spec: TomlViewSpec<'v>) -> Self::View<'v>
    where
        'a: 'v,
    {
        Self::View::from(TomlTreeInput {
            arena: spec.arena,
            source: spec.source,
            bom: spec.bom,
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
    ) -> Result<SyntaxAcceptance, WalkError> {
        if TomlFileRecognition::from(file) == TomlFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let bytes = <&[u8]>::from(source);
        let Ok(source_len_u32) = u32::try_from(bytes.len()) else {
            return Err(WalkError::Library);
        };
        let source_len = Offset::from(source_len_u32);
        let Ok(full_text) = str::from_utf8(bytes) else {
            return Err(WalkError::Rejected);
        };
        let (body_text, bom) = match full_text.strip_prefix(BOM) {
            Some(stripped) => (stripped, Offset::from(3_u32)),
            None => (full_text, Offset::from(0_u32)),
        };

        schemas::reset_storage(self.storage);
        self.adapter
            .instruments
            .measure(TomlPoint::Parse.into(), || {
                parse::parse_into_storage(SourceText(body_text), bom, source_len, self.storage);
            });
        if !self.storage.errors.is_empty() {
            for &span in &self.storage.errors {
                self.consumer.syntax_diagnostic(span);
            }
            schemas::reset_storage(self.storage);
            return Err(WalkError::Rejected);
        }

        let local_storage = core::mem::replace(
            &mut *self.storage,
            TomlTreeStorage {
                arena: TomlTreeArena {
                    nodes: Vec::new(),
                    decoded_text: TomlTextBuf(String::new()),
                },
                errors: Vec::new(),
                decode_buf: TomlTextBuf(String::new()),
                open_stack: Vec::new(),
            },
        );
        let walk_result = {
            let view = self.view(TomlViewSpec {
                arena: &local_storage.arena,
                source: SourceText(body_text),
                bom,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        *self.storage = local_storage;
        schemas::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only `SyntaxTreeServicePort` view over one parsed `TomlTreeArena`.
pub(super) struct TomlTreeService<'ast, I> {
    /// Borrowed flat TOML AST arena for this file.
    arena: &'ast TomlTreeArena,
    /// Borrowed UTF-8 source text (after optional BOM).
    source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Worker instrumentation kit.
    instruments: &'ast I,
    /// Lazily materialized lexical tokens and exact kind bitset.
    lazy_tokens: OnceCell<LazyTomlTokens>,
    /// Lazily materialized TOML `#` comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily materialized immutable canonical dotted `QualifiedName` path table.
    paths: OnceCell<PathTable>,
    /// Reusable per-file scratch buffer for canonical dotted path formatting.
    path_scratch: RefCell<PathScratch>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<TomlTextBuf>,
}

impl<'ast, I> From<TomlTreeInput<'ast, I>> for TomlTreeService<'ast, I> {
    fn from(input: TomlTreeInput<'ast, I>) -> Self {
        Self {
            arena: input.arena,
            source: input.source,
            bom: input.bom,
            instruments: input.instruments,
            lazy_tokens: OnceCell::new(),
            comments: OnceCell::new(),
            paths: OnceCell::new(),
            path_scratch: RefCell::new(PathScratch::empty()),
            expr_key_scratch: RefCell::new(TomlTextBuf(String::new())),
        }
    }
}

impl<I> TomlTreeService<'_, I> {
    /// Lazily collect lexical tokens and their `KindMask` at most once per file.
    #[inline]
    fn ensure_tokens(&self) -> &LazyTomlTokens {
        self.lazy_tokens
            .get_or_init(|| tokens::collect_tokens(self.source, self.bom))
    }
}

/// Preorder traversal frame for `TomlPreorderWalkService`.
enum TomlWalkFrame {
    /// Enter or visit `TomlNodeId`.
    Enter(TomlNodeId),
    /// Leave `TomlNodeId` after all descendants finish.
    Leave(TomlNodeId),
    /// Restore `DescendStructuralOnly` depth and leave `TomlNodeId` after all descendants finish.
    LeaveStructural(TomlNodeId),
}

/// Bound preorder traversal session pairing `TomlTreeService` with one engine visitor.
pub(super) struct TomlPreorderWalkService<'a, T, V> {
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

impl<I, V> PreorderWalkServicePort for TomlPreorderWalkService<'_, TomlTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<TomlNodeId>,
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        let mut kids = NodeList(Vec::with_capacity(16_usize));
        let mut structural_only_depth = 0_usize;
        stack.push(TomlWalkFrame::Enter(self.tree.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                TomlWalkFrame::Leave(node_id) => self.visitor.leave(node_id),
                TomlWalkFrame::LeaveStructural(node_id) => {
                    structural_only_depth = structural_only_depth.saturating_sub(1_usize);
                    self.visitor.leave(node_id);
                }
                TomlWalkFrame::Enter(node_id) => {
                    let AstNodeLookup::Found(ast_node) = schemas::node_at(self.tree.arena, node_id)
                    else {
                        continue;
                    };
                    let kind = syntax_types::kind_bits(Kind::Node(ast_node.kind));
                    let leaf = schemas::is_leaf_kind(ast_node.kind);
                    let interest = if structural_only_depth > 0_usize {
                        self.visitor.structural_interest(kind)
                    } else {
                        self.visitor.interest(kind)
                    };
                    let descend = match interest {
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
                            let decision = if interest == NodeInterest::AncestorsOnly {
                                self.visitor.enter_ancestor(node_id, kind)?
                            } else {
                                let node_facts = self.tree.node(node_id);
                                self.visitor.enter(node_id, node_facts)?
                            };
                            match decision {
                                WalkDecision::Descend => {
                                    stack.push(TomlWalkFrame::Leave(node_id));
                                    Flag::Raised
                                }
                                WalkDecision::DescendStructuralOnly => {
                                    structural_only_depth =
                                        structural_only_depth.saturating_add(1_usize);
                                    stack.push(TomlWalkFrame::LeaveStructural(node_id));
                                    Flag::Raised
                                }
                                WalkDecision::SkipSubtree => Flag::Lowered,
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.0.clear();
                        self.tree.children(node_id, &mut kids);
                        stack.extend(kids.0.iter().rev().copied().map(TomlWalkFrame::Enter));
                    }
                }
            }
        }
        Ok(())
    }
}

impl<I: Instruments> SyntaxTreeServicePort for TomlTreeService<'_, I> {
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
        if let AstNodeLookup::Found(ast_node) = schemas::node_at(self.arena, node) {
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
        if let AstNodeLookup::Found(ast) = schemas::node_at(self.arena, node) {
            schemas::is_leaf_kind(ast.kind)
        } else {
            Flag::Raised
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        if let AstNodeLookup::Found(ast) = schemas::node_at(self.arena, node) {
            schemas::sibling_edges_of(*ast)
        } else {
            SiblingEdges::Neither
        }
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let TomlNodeId(_) = node;
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        let AstNodeLookup::Found(parent) = schemas::node_at(self.arena, node) else {
            return;
        };
        let mut cursor = parent.first_child;
        while let NodeLink::Node(child_id) = cursor {
            out.0.push(child_id);
            cursor = if let AstNodeLookup::Found(child) = schemas::node_at(self.arena, child_id) {
                child.next_sibling
            } else {
                NodeLink::Absent
            };
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        if let FieldChild::Single(child) = self.field_child(node, field) {
            out.0.push(child);
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let AstNodeLookup::Found(ast) = schemas::node_at(self.arena, node) else {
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

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let lazy = self.ensure_tokens();
        tokens::direct_tokens(self.arena, &lazy.tokens, node, selection, &mut out.0);
    }

    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if let Ok(text) =
            facts::borrowed_text_fact(self.arena, node, self.source, self.bom, property)
        {
            return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                text.0.as_bytes(),
            )));
        }
        if property == SyntaxProperty::ExpressionKey {
            let AstNodeLookup::Found(&ast_node) = schemas::node_at(self.arena, node) else {
                return Ok(SyntaxFactBytes::Absent);
            };
            let mut buf = TomlTextBuf(core::mem::take(&mut self.expr_key_scratch.borrow_mut().0));
            buf.0.clear();
            let outcome = match facts::write_expression_key(
                self.arena,
                ast_node,
                node,
                self.source,
                self.bom,
                &mut buf,
            ) {
                Ok(()) => SyntaxFactBytes::from(buf.0.as_str()),
                Err(_) => SyntaxFactBytes::Absent,
            };
            facts::restore_text_buf(buf, &mut self.expr_key_scratch.borrow_mut());
            return Ok(outcome);
        }
        if property == SyntaxProperty::QualifiedName {
            let table = self.paths.get_or_init(|| {
                self.instruments
                    .measure(TomlPoint::Paths.into(), || path::collect_paths(self.arena))
            });
            let mut local =
                core::mem::replace(&mut *self.path_scratch.borrow_mut(), PathScratch::empty());
            let outcome = match table.fill_path(node, &mut local) {
                PathLookup::Found => Ok(SyntaxFactBytes::from(local.as_text().0)),
                PathLookup::Absent => Ok(SyntaxFactBytes::Absent),
                PathLookup::Invariant => Err(WalkError::Library),
            };
            local.restore_into(&mut self.path_scratch.borrow_mut());
            return outcome;
        }
        match self.fact(node, property)? {
            SyntaxValue::Text(text) => Ok(SyntaxFactBytes::Text(text)),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Ok(SyntaxFactBytes::Absent),
        }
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
                    facts::node_local_fact(self.arena, node, self.source, self.bom, property)
                        .unwrap_or(SyntaxValue::Absent),
                )
            }
            SyntaxProperty::QualifiedName => {
                let table = self.paths.get_or_init(|| {
                    self.instruments
                        .measure(TomlPoint::Paths.into(), || path::collect_paths(self.arena))
                });
                let mut local =
                    core::mem::replace(&mut *self.path_scratch.borrow_mut(), PathScratch::empty());
                let result = match table.fill_path(node, &mut local) {
                    PathLookup::Found => Ok(SyntaxValue::Text(local.as_text().0.into())),
                    PathLookup::Absent => Ok(SyntaxValue::Absent),
                    PathLookup::Invariant => Err(WalkError::Library),
                };
                local.restore_into(&mut self.path_scratch.borrow_mut());
                result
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
            | SyntaxProperty::ConstantKey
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
            Ok(SyntaxValue::Text(text.0.into()))
        } else {
            Err(WalkError::Unsupported)
        }
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.ensure_tokens().token_kinds[kind]
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        let lazy = self.ensure_tokens();
        let target = if span.start < span.end {
            span
        } else {
            self.node(node).span
        };
        tokens::slice_tokens_in_span(&lazy.tokens, target, selection, &mut out.0);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let lazy = self.ensure_tokens();
        for &tok in &lazy.tokens {
            if selection[TokenProbe {
                kind: tok.kind,
                significance: tok.significance,
            }] == Flag::Raised
            {
                out.0.push(tok);
            }
        }
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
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
    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }

    #[inline]
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    #[inline]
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

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let TomlNodeId(_) = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let TomlNodeId(_) = node;
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => NodeLookup::Absent,
        }
    }

    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        ancestors.0.clear();
        self.semantic_edge(node, edge)
    }

    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        let TomlNodeId(_) = node;
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => Flag::Lowered,
        }
    }
}
