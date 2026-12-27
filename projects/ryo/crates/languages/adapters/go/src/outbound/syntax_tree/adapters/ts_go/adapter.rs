//! Zero-copy `SyntaxTreeServicePort` over `tree-sitter-go`.

mod session;

pub(super) use self::session::TsGoSessionService;
use super::passes::{
    bindings,
    bindings_scope::{self, LocatedAnchor, SemanticAnchorTarget},
    children, literals, qualified, scanner, tokens,
    walk::TsGoPreorderWalkService,
};
use super::schemas;
use super::types::{
    BindingsScratch, CommentScratch, GoBindingsBuf, GoBindingsView, GoGrammarTables, GoNode,
    MappedNode, ParserSlot, QualifiedParts, QualifiedQuery, QualifiedState, SourceText, TsGoPoint,
    TsGoStorage, TsGoTreeInput,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell, RefMut};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FieldChild, KindMask, NodeFacts, NodeLookup, NodeOperator,
    OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree::service::{
    collect_file_tokens, collect_span_tokens,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::walk::concepts::tree_consumer::interface::TreeConsumerServicePort;
use ryo_language::{ByteSpan, FieldCode, Flag, Instruments, KindBits, Offset, SyntaxProperty};
use std::sync::Arc;
use tree_sitter::{Node as TsNode, TreeCursor};

/// Zero-shadow-tree Go syntax-tree outbound adapter.
pub(super) struct SyntaxTreeTsGoAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
    /// Shared O(1) grammar lookup tables built once at adapter construction.
    tables: Arc<GoGrammarTables>,
}

impl<I: Clone> Clone for SyntaxTreeTsGoAdapter<I> {
    fn clone(&self) -> Self {
        Self {
            instruments: self.instruments.clone(),
            tables: Arc::clone(&self.tables),
        }
    }
}

impl<I> SyntaxTreeTsGoAdapter<I>
where
    I: Instruments,
{
    /// Bind worker instruments and shared lookup tables once.
    pub(super) const fn new(instruments: I, tables: Arc<GoGrammarTables>) -> Self {
        Self {
            instruments,
            tables,
        }
    }
}

impl<I> SyntaxTreeOutboundPort for SyntaxTreeTsGoAdapter<I>
where
    I: Instruments,
{
    type Storage = TsGoStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TsGoPoint::Storage.into(), || TsGoStorage {
                parser: ParserSlot::Uninitialized,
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

/// Downgrade a populated worker-local comments buffer to an immutable `'ast` slice.
#[inline]
fn freeze_comments(buf: &mut Vec<RawComment>) -> &[RawComment] {
    buf.as_slice()
}

/// Downgrade a populated worker-local bindings buffer to an immutable `'ast` view.
#[inline]
fn freeze_bindings(buf: &mut GoBindingsBuf) -> GoBindingsView<'_> {
    GoBindingsView::Ready(buf)
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one live `tree_sitter::Tree`.
pub(super) struct TsGoTreeService<'ast, I> {
    /// Root `source_file` node handle.
    root: TsNode<'ast>,
    /// Borrowed UTF-8 Go source text (after optional BOM).
    source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Shared O(1) `tree-sitter-go` lookup tables.
    tables: &'ast Arc<GoGrammarTables>,
    /// Exclusive worker instrumentation kit.
    instruments: &'ast I,
    /// Lazily initialized reusable per-file `TreeCursor` avoiding C-heap allocations on skipped files.
    cursor: OnceCell<RefCell<TreeCursor<'ast>>>,
    /// Lazily computed exact bitset of lexical token kinds present in the file.
    token_kinds: OnceCell<KindMask>,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized file comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily resolved file-level imports and per-top-level-item shadowing caches.
    qualified: OnceCell<QualifiedState<'ast>>,
    /// Borrowed worker-local mutable bindings buffer consumed at most once on demand.
    bindings_scratch: RefCell<BindingsScratch<'ast>>,
    /// Lazily resolved lexical scopes, symbol read/write counts, and anchor coordinates.
    bindings: OnceCell<GoBindingsView<'ast>>,
}

impl<'ast, I> From<TsGoTreeInput<'ast, I>> for TsGoTreeService<'ast, I> {
    fn from(input: TsGoTreeInput<'ast, I>) -> Self {
        Self {
            root: input.root,
            source: input.source,
            bom: input.bom,
            tables: input.tables,
            instruments: input.instruments,
            cursor: OnceCell::new(),
            token_kinds: OnceCell::new(),
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            qualified: OnceCell::new(),
            bindings_scratch: RefCell::new(BindingsScratch::Available(input.bindings)),
            bindings: OnceCell::new(),
        }
    }
}

impl<'ast, I> TsGoTreeService<'ast, I>
where
    I: Instruments,
{
    /// Borrow the precomputed `tree-sitter-go` grammar lookup tables.
    #[inline]
    pub(super) fn tables(&self) -> &'ast GoGrammarTables {
        self.tables
    }

    /// Leading BOM byte shift for this Go file.
    #[inline]
    pub(super) const fn bom(&self) -> Offset {
        self.bom
    }

    /// Borrow the lazily initialized reusable per-file `TreeCursor`.
    #[inline]
    pub(super) fn borrow_cursor(&self) -> RefMut<'_, TreeCursor<'ast>> {
        self.cursor
            .get_or_init(|| RefCell::new(self.root.walk()))
            .borrow_mut()
    }

    /// Map a `tree_sitter::Node` to its Ryo `KindBits` in O(1).
    #[inline]
    pub(super) fn kind_bits_of(&self, node: TsNode<'ast>) -> KindBits {
        match self.tables.node_by_id.get(usize::from(node.kind_id())) {
            Some(&MappedNode::Known(kind)) => syntax_types::kind_bits(Kind::Node(kind)),
            Some(&MappedNode::NotNode) | None => syntax_types::kind_bits(Kind::Extra(Extra::Error)),
        }
    }

    /// Resolve `OperatorTag` for a known Go `Node` kind, borrowing `self.cursor` only when required.
    #[inline]
    pub(super) fn operator_tag_of(&self, node: TsNode<'ast>, kind: Node) -> OperatorTag {
        match tokens::operator_tag_fast(node, kind, self.tables) {
            tokens::OperatorTagFast::Resolved(tag) => tag,
            tokens::OperatorTagFast::ScanImplicit => {
                let mut cursor = self.borrow_cursor();
                tokens::scan_implicit_operator_tag(node, kind, self.tables, &mut cursor)
            }
        }
    }

    /// Build `NodeFacts` for `go_node`.
    #[inline]
    pub(super) fn facts_of(&self, go_node: GoNode<'ast>) -> NodeFacts {
        let (kind, tag) = match self
            .tables
            .node_by_id
            .get(usize::from(go_node.inner.kind_id()))
        {
            Some(&MappedNode::Known(node_kind)) => (
                syntax_types::kind_bits(Kind::Node(node_kind)),
                self.operator_tag_of(go_node.inner, node_kind),
            ),
            Some(&MappedNode::NotNode) | None => (
                syntax_types::kind_bits(Kind::Extra(Extra::Error)),
                OperatorTag::Absent,
            ),
        };
        NodeFacts {
            kind,
            field: go_node.field,
            tag,
            span: schemas::node_span(go_node.inner, self.bom),
        }
    }

    /// Lazily construct or borrow the file-level imports and per-top-level-item shadow cache.
    #[inline]
    fn ensure_qualified(&self) -> &QualifiedState<'ast> {
        self.qualified.get_or_init(|| {
            self.instruments.measure(TsGoPoint::Qualified.into(), || {
                qualified::collect_file_imports(self.root, self.source, self.tables)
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
                        let mut cursor = self.borrow_cursor();
                        bindings::collect_bindings(
                            self.root,
                            self.source,
                            self.bom,
                            self.tables,
                            &mut cursor,
                            buf,
                        );
                    });
                    freeze_bindings(buf)
                }
                BindingsScratch::Taken => GoBindingsView::Empty,
            }
        })
    }

    /// Resolve `SyntaxProperty::ScopeId` lazily by descending from root to `node` with one cursor.
    #[inline]
    fn resolve_scope_id(&self, node: TsNode<'ast>) -> SyntaxValue {
        let GoBindingsView::Ready(table) = self.ensure_bindings() else {
            return SyntaxValue::Number(0_i64.into());
        };
        if let Some(&scope_id) = table.scope_by_node.get(&node.id()) {
            return SyntaxValue::Number(i64::from(scope_id).into());
        }
        let target_id = node.id();
        let target_start = node.start_byte();
        let target_end = node.end_byte();
        let mut cursor = self.borrow_cursor();
        cursor.reset(self.root);
        let mut enclosing = 0_u32;
        loop {
            let curr = cursor.node();
            if curr.start_byte() <= target_start && target_end <= curr.end_byte() {
                if let Some(&scope_id) = table.scope_by_node.get(&curr.id()) {
                    enclosing = scope_id;
                }
                if curr.id() == target_id {
                    break;
                }
                if cursor.goto_first_child_for_byte(target_start).is_none() {
                    break;
                }
            } else if curr.start_byte() <= target_start {
                if !cursor.goto_next_sibling() {
                    break;
                }
            } else {
                break;
            }
        }
        SyntaxValue::Number(i64::from(enclosing).into())
    }
}

impl<'ast, I> SyntaxTreeServicePort for TsGoTreeService<'ast, I>
where
    I: Instruments,
{
    type Node = GoNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TsGoPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        GoNode {
            inner: self.root,
            field: FieldCode::NO_FIELD,
            edges: SiblingEdges::Neither,
        }
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.facts_of(node)
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.kind_bits_of(node.inner)
    }

    #[inline]
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch<R>, WalkError>
    {
        use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
        if property == SyntaxProperty::StaticName {
            return Ok(
                match literals::with_static_name_bytes(
                    node.inner,
                    self.source,
                    self.tables,
                    inspect,
                ) {
                    Ok(value) => FactBytesMatch::Found(value),
                    Err(_) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::QualifiedName {
            let QualifiedParts::Parts { pkg, member } =
                qualified::extract_parts(node.inner, self.source, self.tables)
            else {
                return Ok(FactBytesMatch::Absent);
            };
            let state = self.ensure_qualified();
            if state.imports.is_empty() {
                return Ok(FactBytesMatch::Absent);
            }
            let mut cursor = self.borrow_cursor();
            return Ok(qualified::with_qualified_bytes(
                state,
                QualifiedQuery {
                    root: self.root,
                    node: node.inner,
                    pkg,
                    member,
                    source: self.source,
                    tables: self.tables,
                },
                &mut cursor,
                inspect,
            ));
        }
        if property == SyntaxProperty::StringDecoded {
            return Ok(
                match literals::with_string_decoded_bytes(
                    node.inner,
                    self.source,
                    self.tables,
                    inspect,
                ) {
                    Ok(value) => FactBytesMatch::Found(value),
                    Err(_) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::NumericDigits {
            return Ok(
                match literals::with_numeric_digits_bytes(
                    node.inner,
                    self.source,
                    self.tables,
                    inspect,
                ) {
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
        match self
            .tables
            .leaf_by_id
            .get(usize::from(node.inner.kind_id()))
        {
            Some(&flag) => flag,
            None => Flag::Lowered,
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        node.edges
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let mut cursor = self.borrow_cursor();
        tokens::operator_of(node.inner, self.bom, self.tables, &mut cursor)
    }

    #[inline]
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let mut cursor = self.borrow_cursor();
        children::push_children(node, self.tables, &mut cursor, out);
    }

    #[inline]
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let mut cursor = self.borrow_cursor();
        children::push_field_children(node, field, self.tables, &mut cursor, out);
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let mut cursor = self.borrow_cursor();
        children::find_field_child(node, field, self.tables, &mut cursor)
    }

    #[inline]
    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let mut cursor = self.borrow_cursor();
        tokens::direct_tokens(
            node.inner,
            self.source,
            self.bom,
            self.tables,
            selection,
            &mut cursor,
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
                    literals::node_local_fact(node.inner, self.source, self.tables, property)
                        .unwrap_or(SyntaxValue::Absent),
                )
            }
            SyntaxProperty::QualifiedName => {
                let QualifiedParts::Parts { pkg, member } =
                    qualified::extract_parts(node.inner, self.source, self.tables)
                else {
                    return Ok(SyntaxValue::Absent);
                };
                let state = self.ensure_qualified();
                if state.imports.is_empty() {
                    return Ok(SyntaxValue::Absent);
                }
                let mut cursor = self.borrow_cursor();
                match qualified::with_qualified_bytes(
                    state,
                    QualifiedQuery {
                        root: self.root,
                        node: node.inner,
                        pkg,
                        member,
                        source: self.source,
                        tables: self.tables,
                    },
                    &mut cursor,
                    |bytes| {
                        str::from_utf8(bytes)
                            .map_or(SyntaxValue::Absent, |text| SyntaxValue::Text(text.into()))
                    },
                ) {
                    ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch::Found(
                        val,
                    ) => Ok(val),
                    ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch::Absent => {
                        Ok(SyntaxValue::Absent)
                    }
                }
            }
            SyntaxProperty::ScopeId => Ok(self.resolve_scope_id(node.inner)),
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
                    schemas::node_span(node.inner, self.bom),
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
        let owner_span = schemas::node_span(owner.inner, self.bom);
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
        let present = *self
            .token_kinds
            .get_or_init(|| scanner::collect_token_kinds(self.source));
        TokenKindMasks::supported(present, present)
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        let mask = self
            .token_kinds
            .get_or_init(|| scanner::collect_token_kinds(self.source));
        mask[kind]
    }

    fn comments(&self) -> &[RawComment] {
        if let Some(mask) = self.token_kinds.get()
            && mask[syntax_types::kind_bits(Kind::Token(Token::Comment))] == Flag::Lowered
        {
            return &[];
        }
        self.comments.get_or_init(|| {
            let mut slot = self.comments_scratch.borrow_mut();
            match core::mem::replace(&mut *slot, CommentScratch::Taken) {
                CommentScratch::Available(buf) => {
                    self.instruments.measure(TsGoPoint::Comments.into(), || {
                        scanner::collect_comments_into(self.source, self.bom, buf);
                    });
                    freeze_comments(buf)
                }
                CommentScratch::Taken => &[],
            }
        })
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        match entry.field {
            FieldCode(_) => Err(WalkError::Unsupported),
        }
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
        let SemanticAnchorTarget::Found {
            anchor_id,
            anchor_start,
            anchor_end,
        } = bindings_scope::semantic_target(table, schemas::node_span(node.inner, self.bom), edge)
        else {
            return NodeLookup::Absent;
        };
        let mut cursor = self.borrow_cursor();
        let LocatedAnchor::Found {
            node: target_ts,
            field,
        } = bindings_scope::locate_anchor_and_field(
            self.root,
            anchor_id,
            anchor_start,
            anchor_end,
            self.tables,
            &mut cursor,
        )
        else {
            return NodeLookup::Absent;
        };
        let edges = if target_ts.id() == self.root.id() {
            SiblingEdges::Neither
        } else {
            SiblingEdges::Both
        };
        NodeLookup::Found(GoNode {
            inner: target_ts,
            field,
            edges,
        })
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
        let SemanticAnchorTarget::Found {
            anchor_id,
            anchor_start,
            anchor_end,
        } = bindings_scope::semantic_target(table, schemas::node_span(node.inner, self.bom), edge)
        else {
            return NodeLookup::Absent;
        };
        let mut cursor = self.borrow_cursor();
        let LocatedAnchor::Found {
            node: target_ts,
            field,
        } = bindings_scope::locate_anchor_with_ancestors(
            self.root,
            anchor_id,
            anchor_start,
            anchor_end,
            self.tables,
            &mut cursor,
            ancestors,
        )
        else {
            return NodeLookup::Absent;
        };
        let edges = if target_ts.id() == self.root.id() {
            SiblingEdges::Neither
        } else {
            SiblingEdges::Both
        };
        NodeLookup::Found(GoNode {
            inner: target_ts,
            field,
            edges,
        })
    }

    #[inline]
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        let GoBindingsView::Ready(table) = self.ensure_bindings() else {
            return Flag::Lowered;
        };
        match bindings_scope::semantic_target(table, schemas::node_span(node.inner, self.bom), edge)
        {
            SemanticAnchorTarget::Found { .. } => Flag::Raised,
            SemanticAnchorTarget::Absent => Flag::Lowered,
        }
    }
}
