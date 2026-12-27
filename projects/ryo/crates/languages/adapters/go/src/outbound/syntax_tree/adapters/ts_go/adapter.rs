//! Zero-copy flat-preorder `SyntaxTreeServicePort` for Go backed by `ryo_parser_go`.

mod session;

pub(super) use self::session::TsGoSessionService;
use super::passes::{
    bindings, bindings_scope, literals, qualified, tokens, walk::TsGoPreorderWalkService,
};
use super::schemas;
use super::types::{
    BindingsScratch, CommentScratch, GoBindingsBuf, GoFlatNode, GoNode, QualifiedParts,
    QualifiedQuery, QualifiedState, SourceText, TsGoPoint, TsGoStorage, TsGoTreeInput,
};
use crate::domain::extras::types::Extra;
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
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, KindMask,
    NodeFacts, NodeLookup, NodeOperator, ScopedDirective, SemanticEdge, SemanticSummaryMask,
    SiblingEdges, SyntaxToken, TokenKindMasks, TokenSelection, TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree::service::{
    collect_file_tokens, collect_span_tokens,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{ByteSpan, FieldCode, Flag, Instruments, KindBits, Offset, SyntaxProperty};
use ryo_parser::{NodeIndex, ParserServicePort as _, ParserSource};
use ryo_parser_go::{GoLexToken, GoOperator, GoParser, scan_comments};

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
                parser: GoParser.storage(),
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

/// Read-only zero-copy `SyntaxTreeServicePort` view over one 16-byte flat preorder Go AST slice.
pub(super) struct TsGoTreeService<'ast, I> {
    /// Borrowed 16-byte flat preorder Go AST nodes for this file (guaranteed non-empty and validated).
    nodes: &'ast [GoFlatNode],
    /// Validated root `SourceFile` node at index `0`.
    root_node: GoFlatNode,
    /// Borrowed 1-to-1 preorder parent index table aligned with `nodes`.
    parents: &'ast [NodeIndex],
    /// Borrowed 1-to-1 preorder operator tag table aligned with `nodes`.
    operators: &'ast [GoOperator],
    /// Borrowed pre-lexed Go tokens for this file.
    tokens: &'ast [GoLexToken],
    /// Exact lexical token-kind bitset accumulated during lexing.
    token_kinds: KindMask,
    /// Borrowed full UTF-8 Go source text.
    source: SourceText<'ast>,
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
    bindings: OnceCell<&'ast GoBindingsBuf>,
    /// Lazily computed sound file-level semantic summary bitmask.
    semantic_summary: OnceCell<SemanticSummaryMask>,
}

impl<'ast, I> From<TsGoTreeInput<'ast, I>> for TsGoTreeService<'ast, I> {
    fn from(input: TsGoTreeInput<'ast, I>) -> Self {
        Self {
            nodes: input.nodes,
            root_node: input.root_node,
            parents: input.parents,
            operators: input.operators,
            tokens: input.tokens,
            token_kinds: input.token_kinds,
            source: input.source,
            instruments: input.instruments,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings_scratch: RefCell::new(BindingsScratch::Available(input.bindings)),
            bindings: OnceCell::new(),
            semantic_summary: OnceCell::new(),
        }
    }
}

impl<'ast, I: Instruments> TsGoTreeService<'ast, I> {
    /// Borrow the 16-byte flat preorder Go AST node slice.
    #[inline]
    pub(super) fn nodes(&self) -> &'ast [GoFlatNode] {
        self.nodes
    }

    /// Resolve a `GoNode` handle to its validated [`GoFlatNode`], failing loudly on out-of-bounds indices.
    #[inline]
    fn flat_node(&self, node: GoNode) -> GoFlatNode {
        let idx = schemas::u32_to_usize(node.0);
        assert!(
            idx < self.nodes.len(),
            "invalid GoNode index {idx} out of {} flat nodes",
            self.nodes.len()
        );
        match self.nodes.get(idx) {
            Some(&flat) => flat,
            None => self.root_node,
        }
    }

    /// Look up the 1-byte [`GoOperator`] aligned with preorder index `idx`.
    #[inline]
    fn operator_at(&self, idx: usize) -> GoOperator {
        match self.operators.get(idx) {
            Some(&op) => op,
            None => GoOperator::None,
        }
    }

    /// Build `NodeFacts` for an already-fetched [`GoFlatNode`] at preorder `idx`.
    #[inline]
    pub(super) fn facts_of(&self, idx: usize, flat: GoFlatNode) -> NodeFacts {
        NodeFacts {
            kind: schemas::flat_kind_bits(flat.kind()),
            field: schemas::flat_field_code(flat.field()),
            tag: schemas::flat_operator_tag(flat.kind(), self.operator_at(idx)),
            span: schemas::flat_span(flat),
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

    /// Lazily populate and freeze the reusable worker-local Go lexical binding tables without silent fallback.
    #[inline]
    fn ensure_bindings(&self) -> Result<&'ast GoBindingsBuf, WalkError> {
        if let Some(&table) = self.bindings.get() {
            return Ok(table);
        }
        let mut slot = self.bindings_scratch.borrow_mut();
        let BindingsScratch::Available(buf) =
            core::mem::replace(&mut *slot, BindingsScratch::Taken)
        else {
            return Err(WalkError::Library);
        };
        self.instruments.measure(TsGoPoint::Bindings.into(), || {
            bindings::collect_bindings(self.nodes, self.operators, self.source, buf);
        });
        let frozen: &'ast GoBindingsBuf = buf;
        if self.bindings.set(frozen).is_err() {
            return Err(WalkError::Library);
        }
        Ok(frozen)
    }

    /// Resolve `SyntaxProperty::ScopeId` lazily in O(depth) by walking `self.parents`.
    #[inline]
    fn resolve_scope_id(&self, node: GoNode) -> Result<SyntaxValue, WalkError> {
        let table = self.ensure_bindings()?;
        let mut curr = node;
        loop {
            if let Some(&scope_id) = table.scope_by_node.get(&curr.0) {
                return Ok(SyntaxValue::Number(i64::from(scope_id).into()));
            }
            if curr.0 == 0_u32 {
                break;
            }
            let Some(&parent) = self.parents.get(schemas::u32_to_usize(curr.0)) else {
                break;
            };
            curr = GoNode(u32::from(parent));
        }
        Ok(SyntaxValue::Number(0_i64.into()))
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
        let flat = self.flat_node(node);
        self.facts_of(schemas::u32_to_usize(node.0), flat)
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        schemas::flat_kind_bits(self.flat_node(node).kind())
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
                    parents: self.parents,
                    operators: self.operators,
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
        if property == SyntaxProperty::ExpressionKey {
            return Ok(
                match literals::with_expression_key_bytes(
                    self.nodes,
                    self.tokens,
                    node,
                    self.source,
                    inspect,
                ) {
                    Ok(value) => FactBytesMatch::Found(value),
                    Err(_) => FactBytesMatch::Absent,
                },
            );
        }
        match self.fact(node, property)? {
            SyntaxValue::Text(text) => Ok(FactBytesMatch::Found(inspect(text.as_bytes()))),
            SyntaxValue::Expression(expr) => {
                Ok(FactBytesMatch::Found(inspect(expr.shape.as_bytes())))
            }
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Ok(FactBytesMatch::Absent),
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::flat_is_leaf(self.flat_node(node).kind())
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        schemas::sibling_edges_of(self.flat_node(node).sibling_position())
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        tokens::operator_of(self.nodes, self.operators, self.tokens, node)
    }

    #[inline]
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        let mut child = node.0.saturating_add(1_u32);
        while child < end {
            out.push(GoNode(child));
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            child = u32::from(cflat.subtree_end());
        }
    }

    #[inline]
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        let mut child = node.0.saturating_add(1_u32);
        while child < end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            if schemas::flat_field_code(cflat.field()) == field {
                out.push(GoNode(child));
            }
            child = u32::from(cflat.subtree_end());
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
        let need_comments = if selection.accepts(comment_bits, TokenSignificance::Trivia)
            == Flag::Raised
            || selection.accepts(ws_bits, TokenSignificance::Trivia) == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        let comments = if need_comments == Flag::Raised {
            self.comments()
        } else {
            &[]
        };
        tokens::direct_tokens(
            tokens::DirectTokensQuery {
                nodes: self.nodes,
                operators: self.operators,
                tokens: self.tokens,
                comments,
                node,
                source: self.source,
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
            | SyntaxProperty::ExpressionPure => Ok(literals::node_local_fact(
                self.nodes,
                self.operators,
                self.tokens,
                node,
                self.source,
                property,
            )
            .unwrap_or(SyntaxValue::Absent)),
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
                        parents: self.parents,
                        operators: self.operators,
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
            SyntaxProperty::ScopeId => self.resolve_scope_id(node),
            SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingDeclaration => {
                let table = self.ensure_bindings()?;
                Ok(bindings_scope::query_binding(table, node, property))
            }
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
        let owner_span = schemas::node_span(self.nodes, owner);
        if token.span.start < owner_span.start || token.span.end > owner_span.end {
            return Ok(SyntaxValue::Absent);
        }
        if property == SyntaxProperty::StaticName {
            let start = schemas::u32_to_usize(u32::from(token.span.start));
            let end = schemas::u32_to_usize(u32::from(token.span.end));
            match self.source.0.get(start..end) {
                Some(text) => Ok(SyntaxValue::Text(text.into())),
                None => Ok(SyntaxValue::Absent),
            }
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
                        scan_comments(ParserSource::from(self.source.0), |comment| {
                            buf.push(RawComment {
                                span: ByteSpan {
                                    start: Offset::from(u32::from(comment.span.start)),
                                    end: Offset::from(u32::from(comment.span.end)),
                                },
                                body: ByteSpan {
                                    start: Offset::from(u32::from(comment.body.start)),
                                    end: Offset::from(u32::from(comment.body.end)),
                                },
                            });
                        });
                    });
                    buf.as_slice()
                }
                CommentScratch::Taken => &[],
            }
        })
    }

    fn scoped_directives(&self, out: &mut Vec<ScopedDirective>) {
        out.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        let mask = *self.semantic_summary.get_or_init(|| {
            let bindings = self.ensure_bindings();
            let ready = match bindings {
                Ok(_) => Flag::Raised,
                Err(_) => Flag::Lowered,
            };
            assert_eq!(
                ready,
                Flag::Raised,
                "Go bindings scratch must be available for semantic_summary"
            );
            match bindings {
                Ok(table) => bindings_scope::compute_semantic_summary(table),
                Err(_) => SemanticSummaryMask::EMPTY,
            }
        });
        FileSemanticSummary::Supported(mask)
    }

    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut Vec<Self::Node>) {
        out.clear();
        let bindings = self.ensure_bindings();
        let ready = match bindings {
            Ok(_) => Flag::Raised,
            Err(_) => Flag::Lowered,
        };
        assert_eq!(
            ready,
            Flag::Raised,
            "Go bindings scratch must be available for binding_nodes"
        );
        let Ok(table) = bindings else {
            return;
        };
        bindings_scope::binding_nodes(table, filter, out);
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
        let bindings = self.ensure_bindings();
        let ready = match bindings {
            Ok(_) => Flag::Raised,
            Err(_) => Flag::Lowered,
        };
        assert_eq!(
            ready,
            Flag::Raised,
            "Go bindings scratch must be available for semantic_edge lookup"
        );
        let Ok(table) = bindings else {
            return NodeLookup::Absent;
        };
        bindings_scope::semantic_target(table, node, edge)
    }

    #[inline]
    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let bindings = self.ensure_bindings();
        let ready = match bindings {
            Ok(_) => Flag::Raised,
            Err(_) => Flag::Lowered,
        };
        assert_eq!(
            ready,
            Flag::Raised,
            "Go bindings scratch must be available for semantic_edge_with_ancestors lookup"
        );
        let Ok(table) = bindings else {
            return NodeLookup::Absent;
        };
        let found = bindings_scope::semantic_target(table, node, edge);
        if let NodeLookup::Found(target) = found {
            bindings_scope::push_ancestors(self.parents, target, ancestors);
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
