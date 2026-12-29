//! Flat-arena `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `html5gum`.

mod session;
mod walk;

use self::walk::HtmlPreorderWalkService;

use super::constants::{BOM, CHILD_VEC_INIT_CAP, WALK_STACK_INIT_CAP};
use super::passes::{bindings, facts, parse, tokens};
use super::schemas;
use super::types::{
    ArenaNodeKind, FactMiss, HtmlArena, HtmlNode, HtmlParseView, HtmlPoint, HtmlTreeInput,
    HtmlTreeStorage, IdBindingTable, NodeIdx, SourceText,
};
use crate::domain::fields::types::Field;
use crate::domain::syntax::types::{self as syntax_types, HtmlDialect, Kind};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingState, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts,
    NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxToken, TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{ByteSpan, FieldCode, Flag, Instruments, KindBits, Offset, SyntaxProperty};

/// Local read-only syntax-tree view factory bound to one HTML5 session.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed HTML5 file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast,
        Self: 'ast;

    /// Construct a borrowed read-only syntax-tree view over one parsed HTML5 document.
    fn view<'ast>(&'ast self, parsed: HtmlParseView<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
        Self: 'ast;
}

/// Flat-arena HTML5 syntax-tree outbound adapter backed by `html5gum`.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeHtml5GumTreeAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I: Instruments> SyntaxTreeHtml5GumTreeAdapter<I> {
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreeHtml5GumTreeAdapter<I> {
    type Storage = HtmlTreeStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(HtmlPoint::Storage.into(), || HtmlTreeStorage {
                arena: HtmlArena::new(),
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        String::from("html:html5gum_tree")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = HtmlTreeSessionService<'a, I, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable storage.
pub(super) struct HtmlTreeSessionService<'a, I, C> {
    /// Owning adapter carrying instruments.
    adapter: &'a SyntaxTreeHtml5GumTreeAdapter<I>,
    /// Downstream engine consumer walking the borrowed flat arena.
    consumer: &'a mut C,
    /// Reusable worker-local flat-arena storage.
    storage: &'a mut HtmlTreeStorage,
}

impl<'a, I> SyntaxTreeViewServicePort<'a> for SyntaxTreeHtml5GumTreeAdapter<I>
where
    I: Instruments,
{
    type View<'ast>
        = HtmlTreeReader<'ast, I>
    where
        'a: 'ast,
        Self: 'ast;

    #[inline]
    fn view<'ast>(&'ast self, parsed: HtmlParseView<'ast>) -> Self::View<'ast>
    where
        'a: 'ast,
        Self: 'ast,
    {
        Self::View::from(HtmlTreeInput {
            arena: parsed.arena,
            source: parsed.source,
            bom: parsed.bom,
            source_len: parsed.source_len,
            instruments: &self.instruments,
        })
    }
}

impl<'a, I, C>
    From<(
        &'a SyntaxTreeHtml5GumTreeAdapter<I>,
        &'a mut C,
        &'a mut HtmlTreeStorage,
    )> for HtmlTreeSessionService<'a, I, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeHtml5GumTreeAdapter<I>,
            &'a mut C,
            &'a mut HtmlTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

/// Reusable scratch buffers for `direct_tokens` gap projection.
struct DirectTokenScratch {
    /// Collected child spans to subtract from the owner span.
    child_spans: Vec<ByteSpan>,
    /// Iterative worklist for recursing through zero-span implied wrappers.
    pending: Vec<NodeIdx>,
}

/// Read-only flat-arena `SyntaxTreeServicePort` view over one parsed [`HtmlArena`].
pub(super) struct HtmlTreeReader<'ast, I> {
    /// Borrowed flat-arena HTML5 document for this file.
    arena: &'ast HtmlArena,
    /// Borrowed UTF-8 source text (after optional BOM).
    source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Full source length in bytes (including BOM).
    source_len: Offset,
    /// Worker instrumentation kit.
    instruments: &'ast I,
    /// Lazily materialized HTML comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily materialized document-scoped HTML5 `id` binding table.
    bindings: OnceCell<IdBindingTable>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<String>,
    /// Reusable per-file scratch buffers for `direct_tokens`.
    direct_tok_scratch: RefCell<DirectTokenScratch>,
}

impl<'ast, I> From<HtmlTreeInput<'ast, I>> for HtmlTreeReader<'ast, I> {
    fn from(input: HtmlTreeInput<'ast, I>) -> Self {
        Self {
            arena: input.arena,
            source: input.source,
            bom: input.bom,
            source_len: input.source_len,
            instruments: input.instruments,
            comments: OnceCell::new(),
            bindings: OnceCell::new(),
            expr_key_scratch: RefCell::new(String::new()),
            direct_tok_scratch: RefCell::new(DirectTokenScratch {
                child_spans: Vec::new(),
                pending: Vec::new(),
            }),
        }
    }
}

impl<I: Instruments> HtmlTreeReader<'_, I> {
    /// Lazily initialize the HTML5 document-scoped `id` binding table on first demand.
    fn id_bindings(&self) -> &IdBindingTable {
        self.bindings.get_or_init(|| {
            self.instruments.measure(HtmlPoint::Bindings.into(), || {
                bindings::collect_id_bindings(self.arena, self.source)
            })
        })
    }

    /// Count total children (attributes, nodes, template fragment) of `node` in O(k).
    #[inline]
    fn count_children(&self, first_child: NodeIdx) -> usize {
        let mut count = 0_usize;
        let mut cur = first_child;
        while let Ok(idx) = cur.index() {
            let Some(child) = self.arena.nodes.get(idx) else {
                break;
            };
            count += 1_usize;
            cur = child.next_sibling;
        }
        count
    }
}

impl<I: Instruments> SyntaxTreeServicePort for HtmlTreeReader<'_, I> {
    type Node = HtmlNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = HtmlPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        HtmlNode {
            idx: NodeIdx(0_u32),
            field: FieldCode::NO_FIELD,
            edges: SiblingEdges::Neither,
        }
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        let Ok(entry) = facts::resolve_node(self.arena, node) else {
            return NodeFacts {
                kind: syntax_types::kind_bits(Kind::Node(
                    crate::domain::nodes::types::Node::Document,
                )),
                field: node.field,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(0_u32),
                },
            };
        };
        NodeFacts {
            kind: syntax_types::kind_bits(Kind::Node(schemas::node_kind(entry.kind))),
            field: node.field,
            tag: OperatorTag::Absent,
            span: schemas::node_span(entry, self.source_len),
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        facts::resolve_node(self.arena, node)
            .map_or(Flag::Raised, |entry| schemas::is_leaf(entry.kind))
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        node.edges
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let HtmlNode { .. } = node;
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let Ok(entry) = facts::resolve_node(self.arena, node) else {
            return;
        };
        if entry.first_child == NodeIdx::NONE {
            return;
        }
        let total = self.count_children(entry.first_child);
        out.reserve(total);
        let attr_field = FieldCode::from(Field::Attribute);
        let content_field = FieldCode::from(Field::Content);
        let mut index = 0_usize;
        let mut cur = entry.first_child;
        while let Ok(idx) = cur.index() {
            let Some(child) = self.arena.nodes.get(idx) else {
                break;
            };
            let field = match child.kind {
                ArenaNodeKind::Attribute => attr_field,
                ArenaNodeKind::DocumentFragment => content_field,
                ArenaNodeKind::Document
                | ArenaNodeKind::DocumentType
                | ArenaNodeKind::Element
                | ArenaNodeKind::Text
                | ArenaNodeKind::Comment => FieldCode::NO_FIELD,
            };
            out.push(HtmlNode {
                idx: cur,
                field,
                edges: schemas::sibling_edges_at(index, total),
            });
            index += 1_usize;
            cur = child.next_sibling;
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let Ok(entry) = facts::resolve_node(self.arena, node) else {
            return;
        };
        if entry.kind != ArenaNodeKind::Element || entry.first_child == NodeIdx::NONE {
            return;
        }
        let attr_field = FieldCode::from(Field::Attribute);
        let content_field = FieldCode::from(Field::Content);
        let total = self.count_children(entry.first_child);
        if field == attr_field {
            let mut index = 0_usize;
            let mut cur = entry.first_child;
            while let Ok(idx) = cur.index() {
                let Some(child) = self.arena.nodes.get(idx) else {
                    break;
                };
                if child.kind != ArenaNodeKind::Attribute {
                    break;
                }
                out.push(HtmlNode {
                    idx: cur,
                    field: attr_field,
                    edges: schemas::sibling_edges_at(index, total),
                });
                index += 1_usize;
                cur = child.next_sibling;
            }
        } else if field == content_field
            && let Ok(last_i) = entry.last_child.index()
            && let Some(last_node) = self.arena.nodes.get(last_i)
            && last_node.kind == ArenaNodeKind::DocumentFragment
        {
            out.push(HtmlNode {
                idx: entry.last_child,
                field: content_field,
                edges: schemas::sibling_edges_at(total.saturating_sub(1_usize), total),
            });
        } else {
            // Unrecognized field code yields no children.
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let Ok(entry) = facts::resolve_node(self.arena, node) else {
            return FieldChild::Absent;
        };
        if entry.kind != ArenaNodeKind::Element || entry.first_child == NodeIdx::NONE {
            return FieldChild::Absent;
        }
        let attr_field = FieldCode::from(Field::Attribute);
        let content_field = FieldCode::from(Field::Content);
        if field == attr_field {
            if let Ok(first_i) = entry.first_child.index()
                && let Some(first_node) = self.arena.nodes.get(first_i)
                && first_node.kind == ArenaNodeKind::Attribute
            {
                FieldChild::Multiple
            } else {
                FieldChild::Absent
            }
        } else if field == content_field
            && let Ok(last_i) = entry.last_child.index()
            && let Some(last_node) = self.arena.nodes.get(last_i)
            && last_node.kind == ArenaNodeKind::DocumentFragment
        {
            let total = self.count_children(entry.first_child);
            FieldChild::Single(HtmlNode {
                idx: entry.last_child,
                field: content_field,
                edges: schemas::sibling_edges_at(total.saturating_sub(1_usize), total),
            })
        } else {
            FieldChild::Absent
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let mut scratch = self.direct_tok_scratch.borrow_mut();
        let DirectTokenScratch {
            child_spans,
            pending,
        } = &mut *scratch;
        tokens::direct_tokens(
            self.arena,
            node,
            self.source_len,
            selection,
            out,
            child_spans,
            pending,
        );
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        match property {
            SyntaxProperty::StaticName
            | SyntaxProperty::QualifiedName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::StringRaw
            | SyntaxProperty::StringEscaped
            | SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder
            | SyntaxProperty::ExpressionKey => {
                Ok(
                    facts::node_local_fact(self.arena, node, self.source, self.bom, property)
                        .unwrap_or(SyntaxValue::Absent),
                )
            }
            SyntaxProperty::BindingId
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingWrites => {
                let Ok(entry) = facts::resolve_node(self.arena, node) else {
                    return Ok(SyntaxValue::Absent);
                };
                if entry.kind != ArenaNodeKind::Attribute {
                    return Ok(SyntaxValue::Absent);
                }
                let table = self.id_bindings();
                let Ok(info) = bindings::lookup_attr(table, node.idx) else {
                    return Ok(SyntaxValue::Absent);
                };
                if property == SyntaxProperty::BindingAccess {
                    return Ok(SyntaxValue::BindingAccess(info.access));
                }
                let Ok(decl) = bindings::lookup_decl(table, info.decl) else {
                    let unbound = if property == SyntaxProperty::BindingState {
                        SyntaxValue::BindingState(BindingState::Unbound)
                    } else if matches!(
                        property,
                        SyntaxProperty::BindingReads | SyntaxProperty::BindingWrites
                    ) {
                        SyntaxValue::Number(0_i64.into())
                    } else {
                        SyntaxValue::Absent
                    };
                    return Ok(unbound);
                };
                let value = if property == SyntaxProperty::BindingState {
                    SyntaxValue::BindingState(decl.state)
                } else if property == SyntaxProperty::BindingWrites {
                    SyntaxValue::Number(decl.writes.into())
                } else if property == SyntaxProperty::BindingReads {
                    SyntaxValue::Number(decl.reads.into())
                } else if property == SyntaxProperty::BindingId {
                    SyntaxValue::Number(i64::from(u32::from(decl.decl_start)).into())
                } else {
                    SyntaxValue::Absent
                };
                Ok(value)
            }
            SyntaxProperty::ExpressionPure
            | SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericExact
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingKind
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

    #[inline]
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        if property == SyntaxProperty::StaticName {
            return Ok(
                match facts::static_name_str(self.arena, node, self.source) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::StringDecoded {
            return Ok(
                match facts::string_decoded_str(self.arena, node, self.source, self.bom) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::ExpressionKey {
            return Ok(facts::with_expression_key_bytes(
                self.arena,
                node,
                self.source,
                &self.expr_key_scratch,
                inspect,
            ));
        }
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            Ok(FactBytesMatch::Found(inspect(text.as_bytes())))
        } else {
            Ok(FactBytesMatch::Absent)
        }
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        let Ok(entry) = facts::resolve_node(self.arena, owner) else {
            return Ok(SyntaxValue::Absent);
        };
        let owner_span = schemas::node_span(entry, self.source_len);
        if token.span.start < owner_span.start || token.span.end > owner_span.end {
            return Ok(SyntaxValue::Absent);
        }
        if property == SyntaxProperty::StaticName {
            let text = facts::slice_source(self.source, self.bom, token.span);
            if text.is_empty() && token.span.start < token.span.end {
                Ok(SyntaxValue::Absent)
            } else {
                Ok(SyntaxValue::Text(text.into()))
            }
        } else {
            Err(WalkError::Unsupported)
        }
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
        out.extend_from_slice(&self.arena.diagnostics);
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.arena.token_masks.present[kind]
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
        let target = if span.start < span.end {
            span
        } else if let Ok(entry) = facts::resolve_node(self.arena, node) {
            schemas::node_span(entry, self.source_len)
        } else {
            return;
        };
        tokens::span_tokens(&self.arena.tokens, target, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        tokens::file_tokens(&self.arena.tokens, selection, out);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        self.arena.token_masks
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(HtmlPoint::Comments.into(), || {
                tokens::collect_comments(self.arena, self.source, self.bom)
            })
        })
    }

    #[inline]
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    #[inline]
    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>) {
        out.clear();
    }

    #[inline]
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    #[inline]
    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        match filter {
            BindingNodeFilter::ZeroRead
            | BindingNodeFilter::ZeroValueRead
            | BindingNodeFilter::SingleRead
            | BindingNodeFilter::Unbound
            | BindingNodeFilter::AlternativeDeclarations
            | BindingNodeFilter::Shadowed
            | BindingNodeFilter::WriteWithoutRead
            | BindingNodeFilter::AllBindings => out.clear(),
        }
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let HtmlNode { .. } = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let SemanticEdge::Declaration = edge else {
            return NodeLookup::Absent;
        };
        let Ok(entry) = facts::resolve_node(self.arena, node) else {
            return NodeLookup::Absent;
        };
        if entry.kind != ArenaNodeKind::Attribute {
            return NodeLookup::Absent;
        }
        let table = self.id_bindings();
        match bindings::lookup_attr(table, node.idx)
            .and_then(|info| bindings::lookup_decl(table, info.decl))
        {
            Ok(decl) => NodeLookup::Found(decl.element),
            Err(_) => NodeLookup::Absent,
        }
    }

    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let SemanticEdge::Declaration = edge else {
            return NodeLookup::Absent;
        };
        let Ok(entry) = facts::resolve_node(self.arena, node) else {
            return NodeLookup::Absent;
        };
        if entry.kind != ArenaNodeKind::Attribute {
            return NodeLookup::Absent;
        }
        let table = self.id_bindings();
        match bindings::lookup_attr(table, node.idx)
            .and_then(|info| bindings::lookup_decl(table, info.decl))
        {
            Ok(decl) => {
                bindings::collect_decl_ancestors(table, decl, ancestors);
                NodeLookup::Found(decl.element)
            }
            Err(_) => NodeLookup::Absent,
        }
    }

    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
}
