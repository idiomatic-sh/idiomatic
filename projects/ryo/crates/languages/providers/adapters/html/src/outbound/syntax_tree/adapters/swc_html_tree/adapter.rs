//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `swc_html_parser`.

mod session;

use super::constants::{ATOM_GC_THRESHOLD_BYTES, BOM, CHILD_VEC_INIT_CAP, WALK_STACK_INIT_CAP};
use super::passes::{bindings, facts, tokens};
use super::schemas;
use super::types::{
    FactMiss, HtmlInner, HtmlNode, HtmlParseView, HtmlPoint, HtmlTreeInput, HtmlTreeStorage,
    IdBindingTable, SourceText, TokenBuffer,
};
use crate::domain::fields::types::Field;
use crate::domain::syntax::types::{self as syntax_types, HtmlDialect, Kind};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{Cell, OnceCell, RefCell};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingState, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, KindMask,
    NodeFacts, NodeInterest, NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge,
    SiblingEdges, SyntaxToken, TokenKindMasks, TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{ByteSpan, FieldCode, Flag, Instruments, KindBits, Offset, SyntaxProperty};
use swc_html_ast::Document;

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

/// Zero-shadow-tree HTML5 syntax-tree outbound adapter.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeSwcHtmlTreeAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I: Instruments> SyntaxTreeSwcHtmlTreeAdapter<I> {
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreeSwcHtmlTreeAdapter<I> {
    type Storage = HtmlTreeStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(HtmlPoint::Storage.into(), || HtmlTreeStorage {
                tokens: TokenBuffer {
                    spans: Vec::new(),
                    meta: Vec::new(),
                },
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        String::from("html:swc_html_tree")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = HtmlTreeSessionService<'a, I, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable storage.
pub(super) struct HtmlTreeSessionService<'a, I, C> {
    /// Owning adapter carrying instruments.
    adapter: &'a SyntaxTreeSwcHtmlTreeAdapter<I>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local scratch storage.
    storage: &'a mut HtmlTreeStorage,
}

impl<'a, I> SyntaxTreeViewServicePort<'a> for SyntaxTreeSwcHtmlTreeAdapter<I>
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
            document: parsed.document,
            tokens: parsed.tokens,
            diagnostics: parsed.diagnostics,
            source: parsed.source,
            bom: parsed.bom,
            source_len: parsed.source_len,
            instruments: &self.instruments,
        })
    }
}

impl<'a, I, C>
    From<(
        &'a SyntaxTreeSwcHtmlTreeAdapter<I>,
        &'a mut C,
        &'a mut HtmlTreeStorage,
    )> for HtmlTreeSessionService<'a, I, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeSwcHtmlTreeAdapter<I>,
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

/// Read-only zero-copy `SyntaxTreeServicePort` view over one live `swc_html_ast::Document`.
pub(super) struct HtmlTreeReader<'ast, I> {
    /// Borrowed `swc_html_ast::Document` for this file.
    document: &'ast Document,
    /// Worker-local compact token buffer populated lazily on first `tokens(...)` demand.
    tokens: RefCell<&'ast mut TokenBuffer>,
    /// Whether `tokens` has already been materialized for this file.
    tokens_ready: Cell<Flag>,
    /// Recoverable HTML5 parse error spans.
    diagnostics: &'ast [ByteSpan],
    /// Borrowed UTF-8 source text (after optional BOM).
    source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Full source length in bytes (including BOM).
    source_len: Offset,
    /// Lazily computed exact bitset of lexical token kinds present in the document.
    token_kinds: OnceCell<KindMask>,
    /// Worker instrumentation kit.
    instruments: &'ast I,
    /// Lazily materialized HTML comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily materialized document-scoped HTML5 `id` binding table.
    bindings: OnceCell<IdBindingTable<'ast>>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<String>,
}

impl<'ast, I> From<HtmlTreeInput<'ast, I>> for HtmlTreeReader<'ast, I> {
    fn from(input: HtmlTreeInput<'ast, I>) -> Self {
        Self {
            document: input.document,
            tokens: RefCell::new(input.tokens),
            tokens_ready: Cell::new(Flag::Lowered),
            diagnostics: input.diagnostics,
            source: input.source,
            bom: input.bom,
            source_len: input.source_len,
            token_kinds: OnceCell::new(),
            instruments: input.instruments,
            comments: OnceCell::new(),
            bindings: OnceCell::new(),
            expr_key_scratch: RefCell::new(String::new()),
        }
    }
}

impl<'ast, I: Instruments> HtmlTreeReader<'ast, I> {
    /// Lazily materialize lexical tokens into worker-local storage on first `tokens(...)` call.
    fn ensure_tokens(&self) {
        if self.tokens_ready.get() == Flag::Raised {
            return;
        }
        let mut buf = self.tokens.borrow_mut();
        tokens::scan_tokens(self.source, self.bom, &mut buf);
        self.tokens_ready.set(Flag::Raised);
    }

    /// Lazily initialize the HTML5 document-scoped `id` binding table on first demand.
    fn id_bindings(&self) -> &IdBindingTable<'ast> {
        self.bindings.get_or_init(|| {
            self.instruments.measure(HtmlPoint::Bindings.into(), || {
                bindings::collect_id_bindings(self.document, self.bom)
            })
        })
    }
}

/// Preorder traversal frame for `HtmlPreorderWalkService`.
enum HtmlWalkFrame<'ast> {
    /// Enter or visit `HtmlNode`.
    Enter(HtmlNode<'ast>),
    /// Leave `HtmlNode` after all descendants finish.
    Leave(HtmlNode<'ast>),
    /// Restore `DescendStructuralOnly` depth and leave `HtmlNode` after all descendants finish.
    LeaveStructural(HtmlNode<'ast>),
}

/// Bound preorder traversal session pairing `HtmlTreeReader` with one engine visitor.
pub(crate) struct HtmlPreorderWalkService<'a, T, V> {
    /// Borrowed HTML5 syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for HtmlPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<'ast, I, V> PreorderWalkServicePort for HtmlPreorderWalkService<'_, HtmlTreeReader<'ast, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<HtmlNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        let mut kids = Vec::with_capacity(CHILD_VEC_INIT_CAP);
        let mut structural_only_depth = 0_usize;
        stack.push(HtmlWalkFrame::Enter(self.tree.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                HtmlWalkFrame::Leave(node) => self.visitor.leave(node),
                HtmlWalkFrame::LeaveStructural(node) => {
                    structural_only_depth = structural_only_depth.saturating_sub(1_usize);
                    self.visitor.leave(node);
                }
                HtmlWalkFrame::Enter(node) => {
                    let kind = syntax_types::kind_bits(Kind::Node(schemas::node_kind(node)));
                    let leaf = schemas::is_leaf(node);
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
                            self.visitor.visit_leaf(node, self.tree.node(node))?;
                            Flag::Lowered
                        }
                        NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                            let node_facts = self.tree.node(node);
                            match self.visitor.enter(node, node_facts)? {
                                WalkDecision::Descend => {
                                    stack.push(HtmlWalkFrame::Leave(node));
                                    Flag::Raised
                                }
                                WalkDecision::DescendStructuralOnly => {
                                    structural_only_depth =
                                        structural_only_depth.saturating_add(1_usize);
                                    stack.push(HtmlWalkFrame::LeaveStructural(node));
                                    Flag::Raised
                                }
                                WalkDecision::SkipSubtree => Flag::Lowered,
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.clear();
                        self.tree.children(node, &mut kids);
                        stack.extend(kids.iter().rev().copied().map(HtmlWalkFrame::Enter));
                    }
                }
            }
        }
        Ok(())
    }
}

impl<'ast, I: Instruments> SyntaxTreeServicePort for HtmlTreeReader<'ast, I> {
    type Node = HtmlNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = HtmlPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        HtmlNode {
            inner: HtmlInner::Document(self.document),
            field: FieldCode::NO_FIELD,
            edges: SiblingEdges::Neither,
        }
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: syntax_types::kind_bits(Kind::Node(schemas::node_kind(node))),
            field: node.field,
            tag: OperatorTag::Absent,
            span: schemas::node_span(node, self.bom, self.source_len),
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::is_leaf(node)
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
        match node.inner {
            HtmlInner::Document(doc) => {
                let total = doc.children.len();
                out.reserve(total);
                for (index, child) in doc.children.iter().enumerate() {
                    out.push(HtmlNode {
                        inner: schemas::child_inner(child),
                        field: FieldCode::NO_FIELD,
                        edges: schemas::sibling_edges_at(index, total),
                    });
                }
            }
            HtmlInner::Element(elem) => {
                let attr_count = elem.attributes.len();
                let child_count = elem.children.len();
                let content_count = usize::from(elem.content.is_some());
                let total = attr_count + child_count + content_count;
                out.reserve(total);
                let attr_field = FieldCode::from(Field::Attribute);
                for (index, attr) in elem.attributes.iter().enumerate() {
                    out.push(HtmlNode {
                        inner: HtmlInner::Attribute(attr),
                        field: attr_field,
                        edges: schemas::sibling_edges_at(index, total),
                    });
                }
                for (index, child) in elem.children.iter().enumerate() {
                    out.push(HtmlNode {
                        inner: schemas::child_inner(child),
                        field: FieldCode::NO_FIELD,
                        edges: schemas::sibling_edges_at(attr_count + index, total),
                    });
                }
                if let Some(frag) = elem.content.as_ref() {
                    out.push(HtmlNode {
                        inner: HtmlInner::DocumentFragment(frag),
                        field: FieldCode::from(Field::Content),
                        edges: schemas::sibling_edges_at(attr_count + child_count, total),
                    });
                }
            }
            HtmlInner::DocumentFragment(frag) => {
                let total = frag.children.len();
                out.reserve(total);
                for (index, child) in frag.children.iter().enumerate() {
                    out.push(HtmlNode {
                        inner: schemas::child_inner(child),
                        field: FieldCode::NO_FIELD,
                        edges: schemas::sibling_edges_at(index, total),
                    });
                }
            }
            HtmlInner::DocumentType(_)
            | HtmlInner::Attribute(_)
            | HtmlInner::Text(_)
            | HtmlInner::Comment(_) => {}
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let HtmlInner::Element(elem) = node.inner else {
            return;
        };
        let attr_field = FieldCode::from(Field::Attribute);
        let content_field = FieldCode::from(Field::Content);
        let attr_count = elem.attributes.len();
        let child_count = elem.children.len();
        let content_count = usize::from(elem.content.is_some());
        let total = attr_count + child_count + content_count;
        if field == attr_field {
            out.reserve(attr_count);
            for (index, attr) in elem.attributes.iter().enumerate() {
                out.push(HtmlNode {
                    inner: HtmlInner::Attribute(attr),
                    field: attr_field,
                    edges: schemas::sibling_edges_at(index, total),
                });
            }
        } else if field == content_field
            && let Some(frag) = elem.content.as_ref()
        {
            out.push(HtmlNode {
                inner: HtmlInner::DocumentFragment(frag),
                field: content_field,
                edges: schemas::sibling_edges_at(attr_count + child_count, total),
            });
        } else {
            // Unrecognized field code yields no children.
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let HtmlInner::Element(elem) = node.inner else {
            return FieldChild::Absent;
        };
        let attr_field = FieldCode::from(Field::Attribute);
        let content_field = FieldCode::from(Field::Content);
        if field == attr_field {
            if elem.attributes.is_empty() {
                FieldChild::Absent
            } else {
                FieldChild::Multiple
            }
        } else if field == content_field {
            elem.content.as_ref().map_or(FieldChild::Absent, |frag| {
                let total = elem.attributes.len() + elem.children.len() + 1_usize;
                FieldChild::Single(HtmlNode {
                    inner: HtmlInner::DocumentFragment(frag),
                    field: content_field,
                    edges: schemas::sibling_edges_at(total.saturating_sub(1_usize), total),
                })
            })
        } else {
            FieldChild::Absent
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        self.ensure_tokens();
        let buf = self.tokens.borrow();
        tokens::direct_tokens(node, &buf, self.bom, self.source_len, selection, out);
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
                    facts::node_local_fact(node, self.source, self.bom, property)
                        .unwrap_or(SyntaxValue::Absent),
                )
            }
            SyntaxProperty::BindingId
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingWrites => {
                let HtmlInner::Attribute(attr) = node.inner else {
                    return Ok(SyntaxValue::Absent);
                };
                let table = self.id_bindings();
                let Ok(info) = bindings::lookup_attr(table, attr) else {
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
            return Ok(match facts::static_name_str(node) {
                Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
            });
        }
        if property == SyntaxProperty::StringDecoded {
            return Ok(
                match facts::string_decoded_str(node, self.source, self.bom) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::ExpressionKey {
            return Ok(facts::with_expression_key_bytes(
                node,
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
        let owner_span = schemas::node_span(owner, self.bom, self.source_len);
        if token.span.start < owner_span.start || token.span.end > owner_span.end {
            return Ok(SyntaxValue::Absent);
        }
        if property == SyntaxProperty::StaticName {
            let shift = usize::try_from(u32::from(self.bom)).unwrap_or(0_usize);
            let start = usize::try_from(u32::from(token.span.start))
                .unwrap_or(0_usize)
                .saturating_sub(shift);
            let end = usize::try_from(u32::from(token.span.end))
                .unwrap_or(0_usize)
                .saturating_sub(shift);
            Ok(self
                .source
                .0
                .get(start..end)
                .map_or(SyntaxValue::Absent, |text| SyntaxValue::Text(text.into())))
        } else {
            Err(WalkError::Unsupported)
        }
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
        out.extend_from_slice(self.diagnostics);
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        let mask = self.token_kinds.get_or_init(|| {
            if self.tokens_ready.get() == Flag::Raised {
                let buf = self.tokens.borrow();
                tokens::collect_token_kinds(&buf)
            } else {
                tokens::scan_token_kinds(self.source)
            }
        });
        mask[kind]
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
        self.ensure_tokens();
        let buf = self.tokens.borrow();
        let target = if span.start < span.end {
            span
        } else {
            schemas::node_span(node, self.bom, self.source_len)
        };
        tokens::span_tokens(&buf, target, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        self.ensure_tokens();
        let buf = self.tokens.borrow();
        tokens::file_tokens(&buf, selection, out);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(HtmlPoint::Comments.into(), || {
                tokens::collect_comments(self.document, self.source, self.bom)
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
    fn binding_nodes(&self, _filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        out.clear();
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let HtmlNode { .. } = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let SemanticEdge::Declaration = edge else {
            return NodeLookup::Absent;
        };
        let HtmlInner::Attribute(attr) = node.inner else {
            return NodeLookup::Absent;
        };
        let table = self.id_bindings();
        match bindings::lookup_attr(table, attr)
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
        let HtmlInner::Attribute(attr) = node.inner else {
            return NodeLookup::Absent;
        };
        let table = self.id_bindings();
        match bindings::lookup_attr(table, attr)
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
