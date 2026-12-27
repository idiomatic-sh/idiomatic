//! Zero-copy flat-preorder `SyntaxTreeServicePort` for Go backed by a pure-Rust Go 1.24 parser.

mod session;

pub(super) use self::session::TsGoSessionService;
use super::passes::{
    bindings, bindings_scope, literals, qualified, scanner, tokens, walk::TsGoPreorderWalkService,
};
use super::schemas;
use super::types::{
    BindingsScratch, CommentScratch, FlatGoNode, GoBindingsView, GoNode, LexToken, QualifiedParts,
    QualifiedQuery, QualifiedState, SourceText, TsGoPoint, TsGoStorage, TsGoTreeInput,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FactBytesMatch, FieldChild, KindMask, NodeFacts, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenKindMasks,
    TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree::service::{
    collect_file_tokens, collect_span_tokens,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{ByteSpan, FieldCode, Flag, Instruments, KindBits, Offset, SyntaxProperty};

/// Zero-copy pure-Rust flat-preorder Go syntax-tree outbound adapter.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeTsGoAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I: Instruments> SyntaxTreeTsGoAdapter<I> {
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreeTsGoAdapter<I> {
    type Storage = TsGoStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TsGoPoint::Storage.into(), || TsGoStorage {
                nodes: Vec::new(),
                tokens: Vec::new(),
                draft: Vec::new(),
                bindings: bindings_scope::new_bindings_buf(),
                comments: Vec::new(),
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        literals::capabilities()
    }

    fn provider_identity(&self) -> String {
        String::from("go:ts_go")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TsGoSessionService<'a, I, C>
    where
        Self: 'a;
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one flat preorder Go AST slice.
pub(super) struct TsGoTreeService<'ast, I> {
    /// Borrowed flat preorder Go AST nodes for this file.
    nodes: &'ast [FlatGoNode],
    /// Borrowed pre-lexed Go tokens for this file.
    tokens: &'ast [LexToken],
    /// Exact lexical token-kind bitset accumulated during lexing.
    token_kinds: KindMask,
    /// Borrowed UTF-8 Go source text (after optional BOM).
    source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Exclusive worker instrumentation kit.
    instruments: &'ast I,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized file comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily resolved file-level imports and per-scope shadow caches.
    qualified: OnceCell<QualifiedState<'ast>>,
    /// Borrowed worker-local mutable bindings buffer consumed at most once on demand.
    bindings_scratch: RefCell<BindingsScratch<'ast>>,
    /// Lazily resolved lexical scopes, symbol read/write counts, and anchor indices.
    bindings: OnceCell<GoBindingsView<'ast>>,
}

impl<'ast, I> From<TsGoTreeInput<'ast, I>> for TsGoTreeService<'ast, I> {
    fn from(input: TsGoTreeInput<'ast, I>) -> Self {
        Self {
            nodes: input.nodes,
            tokens: input.tokens,
            token_kinds: input.token_kinds,
            source: input.source,
            bom: input.bom,
            instruments: input.instruments,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings_scratch: RefCell::new(BindingsScratch::Available(input.bindings)),
            bindings: OnceCell::new(),
        }
    }
}

impl<'ast, I: Instruments> TsGoTreeService<'ast, I> {
    /// Borrow the flat preorder Go AST node slice.
    #[inline]
    pub(super) fn nodes(&self) -> &'ast [FlatGoNode] {
        self.nodes
    }

    /// Build `NodeFacts` for an already-fetched [`FlatGoNode`].
    #[inline]
    pub(super) fn facts_of(&self, flat: FlatGoNode) -> NodeFacts {
        NodeFacts {
            kind: schemas::flat_kind_bits(flat.kind_raw),
            field: schemas::flat_field_code(flat.field_raw),
            tag: schemas::flat_operator_tag(flat),
            span: schemas::flat_span(flat, self.bom),
        }
    }

    /// Lazily construct or borrow the file-level imports and per-scope shadow cache.
    #[inline]
    fn ensure_qualified(&self) -> &QualifiedState<'ast> {
        self.qualified.get_or_init(|| {
            self.instruments.measure(TsGoPoint::Qualified.into(), || {
                qualified::collect_file_imports(self.nodes, self.source)
            })
        })
    }

    /// Lazily populate and freeze the reusable worker-local Go lexical binding tables.
    #[inline]
    fn ensure_bindings(&self) -> GoBindingsView<'ast> {
        *self.bindings.get_or_init(|| {
            let mut slot = self.bindings_scratch.borrow_mut();
            match core::mem::replace(&mut *slot, BindingsScratch::Taken) {
                BindingsScratch::Available(buf) => {
                    self.instruments.measure(TsGoPoint::Bindings.into(), || {
                        bindings::collect_bindings(self.nodes, self.source, self.bom, buf);
                    });
                    GoBindingsView::Ready(buf)
                }
                BindingsScratch::Taken => GoBindingsView::Empty,
            }
        })
    }

    /// Resolve `SyntaxProperty::ScopeId` lazily in O(depth) by walking `FlatGoNode::parent`.
    #[inline]
    fn resolve_scope_id(&self, node: GoNode) -> SyntaxValue {
        let GoBindingsView::Ready(table) = self.ensure_bindings() else {
            return SyntaxValue::Number(0_i64.into());
        };
        let mut curr = node;
        loop {
            if let Some(&scope_id) = table.scope_by_node.get(&curr.0) {
                return SyntaxValue::Number(i64::from(scope_id).into());
            }
            if curr.0 == 0_u32 {
                break;
            }
            let Some(&flat) = self.nodes.get(schemas::u32_to_usize(curr.0)) else {
                break;
            };
            curr = GoNode(flat.parent);
        }
        SyntaxValue::Number(0_i64.into())
    }
}

impl<I: Instruments> SyntaxTreeServicePort for TsGoTreeService<'_, I> {
    type Node = GoNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TsGoPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        GoNode(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.nodes.get(schemas::u32_to_usize(node.0)).map_or(
            NodeFacts {
                kind: syntax_types::kind_bits(Kind::Node(Node::SourceFile)),
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(0_u32),
                },
            },
            |&flat| self.facts_of(flat),
        )
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.nodes.get(schemas::u32_to_usize(node.0)).map_or_else(
            || syntax_types::kind_bits(Kind::Extra(Extra::Error)),
            |flat| schemas::flat_kind_bits(flat.kind_raw),
        )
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
                match literals::with_static_name_bytes(self.nodes, node, self.source, inspect) {
                    Ok(value) => FactBytesMatch::Found(value),
                    Err(_) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::QualifiedName {
            let QualifiedParts::Parts { pkg, member } =
                qualified::extract_parts(self.nodes, node, self.source)
            else {
                return Ok(FactBytesMatch::Absent);
            };
            let state = self.ensure_qualified();
            if state.imports.is_empty() {
                return Ok(FactBytesMatch::Absent);
            }
            return Ok(qualified::with_qualified_bytes(
                state,
                QualifiedQuery {
                    nodes: self.nodes,
                    node,
                    pkg,
                    member,
                    source: self.source,
                },
                inspect,
            ));
        }
        if property == SyntaxProperty::StringDecoded {
            return Ok(
                match literals::with_string_decoded_bytes(self.nodes, node, self.source, inspect) {
                    Ok(value) => FactBytesMatch::Found(value),
                    Err(_) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::NumericDigits {
            return Ok(
                match literals::with_numeric_digits_bytes(self.nodes, node, self.source, inspect) {
                    Ok(value) => FactBytesMatch::Found(value),
                    Err(_) => FactBytesMatch::Absent,
                },
            );
        }
        match self.fact(node, property)? {
            SyntaxValue::Text(text) => Ok(FactBytesMatch::Found(inspect(text.as_bytes()))),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Ok(FactBytesMatch::Absent),
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        self.nodes
            .get(schemas::u32_to_usize(node.0))
            .map_or(Flag::Raised, |flat| schemas::flat_is_leaf(flat.kind_raw))
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        self.nodes
            .get(schemas::u32_to_usize(node.0))
            .map_or(SiblingEdges::Neither, |flat| flat.edges)
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        tokens::operator_of(self.nodes, self.tokens, node, self.bom)
    }

    #[inline]
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let mut child = node.0.saturating_add(1_u32);
        while child < flat.subtree_end {
            out.push(GoNode(child));
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            child = cflat.subtree_end;
        }
    }

    #[inline]
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let Ok(target) = u8::try_from(field.0) else {
            return;
        };
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let mut child = node.0.saturating_add(1_u32);
        while child < flat.subtree_end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            if cflat.field_raw == target {
                out.push(GoNode(child));
            }
            child = cflat.subtree_end;
        }
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        schemas::find_field_child(self.nodes, node, field)
    }

    #[inline]
    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let comment_bits = syntax_types::kind_bits(Kind::Token(Token::Comment));
        let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
        let need_comments = match selection {
            TokenSelection::All => Flag::Raised,
            TokenSelection::SignificantOnly => Flag::Lowered,
            TokenSelection::Only(mask) => {
                if mask[comment_bits] == Flag::Raised || mask[ws_bits] == Flag::Raised {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
        };
        let comments = if need_comments == Flag::Raised {
            self.comments()
        } else {
            &[]
        };
        tokens::direct_tokens(
            tokens::DirectTokensQuery {
                nodes: self.nodes,
                tokens: self.tokens,
                comments,
                node,
                source: self.source,
                bom: self.bom,
                selection,
            },
            out,
        );
    }

    #[inline]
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
                    literals::node_local_fact(self.nodes, self.tokens, node, self.source, property)
                        .unwrap_or(SyntaxValue::Absent),
                )
            }
            SyntaxProperty::QualifiedName => {
                let QualifiedParts::Parts { pkg, member } =
                    qualified::extract_parts(self.nodes, node, self.source)
                else {
                    return Ok(SyntaxValue::Absent);
                };
                let state = self.ensure_qualified();
                if state.imports.is_empty() {
                    return Ok(SyntaxValue::Absent);
                }
                match qualified::with_qualified_bytes(
                    state,
                    QualifiedQuery {
                        nodes: self.nodes,
                        node,
                        pkg,
                        member,
                        source: self.source,
                    },
                    |bytes| {
                        str::from_utf8(bytes)
                            .map_or(SyntaxValue::Absent, |text| SyntaxValue::Text(text.into()))
                    },
                ) {
                    FactBytesMatch::Found(val) => Ok(val),
                    FactBytesMatch::Absent => Ok(SyntaxValue::Absent),
                }
            }
            SyntaxProperty::ScopeId => Ok(self.resolve_scope_id(node)),
            SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingDeclaration => match self.ensure_bindings() {
                GoBindingsView::Ready(table) => Ok(bindings_scope::query_binding(
                    table,
                    schemas::node_span(self.nodes, node, self.bom),
                    property,
                )),
                GoBindingsView::Empty => Ok(SyntaxValue::Absent),
            },
            SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericExact
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::ConstantKey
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
        let owner_span = schemas::node_span(self.nodes, owner, self.bom);
        if token.span.start < owner_span.start || token.span.end > owner_span.end {
            return Ok(SyntaxValue::Absent);
        }
        if property == SyntaxProperty::StaticName {
            let shift = schemas::u32_to_usize(u32::from(self.bom));
            let start = schemas::u32_to_usize(u32::from(token.span.start)).saturating_sub(shift);
            let end = schemas::u32_to_usize(u32::from(token.span.end)).saturating_sub(shift);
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

    #[inline]
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    #[inline]
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::supported(self.token_kinds, self.token_kinds)
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.token_kinds[kind]
    }

    fn comments(&self) -> &[RawComment] {
        if self.token_kinds[syntax_types::kind_bits(Kind::Token(Token::Comment))] == Flag::Lowered {
            return &[];
        }
        self.comments.get_or_init(|| {
            let mut slot = self.comments_scratch.borrow_mut();
            match core::mem::replace(&mut *slot, CommentScratch::Taken) {
                CommentScratch::Available(buf) => {
                    self.instruments.measure(TsGoPoint::Comments.into(), || {
                        scanner::collect_comments_into(self.source, self.bom, buf);
                    });
                    buf.as_slice()
                }
                CommentScratch::Taken => &[],
            }
        })
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let GoNode(_) = entry;
        Err(WalkError::Unsupported)
    }

    #[inline]
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    #[inline]
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let GoBindingsView::Ready(table) = self.ensure_bindings() else {
            return NodeLookup::Absent;
        };
        bindings_scope::semantic_target(table, schemas::node_span(self.nodes, node, self.bom), edge)
    }

    #[inline]
    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let GoBindingsView::Ready(table) = self.ensure_bindings() else {
            return NodeLookup::Absent;
        };
        let found = bindings_scope::semantic_target(
            table,
            schemas::node_span(self.nodes, node, self.bom),
            edge,
        );
        if let NodeLookup::Found(target) = found {
            bindings_scope::push_ancestors(self.nodes, target, ancestors);
        }
        found
    }

    #[inline]
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        match self.semantic_edge(node, edge) {
            NodeLookup::Found(_) => Flag::Raised,
            NodeLookup::Absent => Flag::Lowered,
        }
    }
}
