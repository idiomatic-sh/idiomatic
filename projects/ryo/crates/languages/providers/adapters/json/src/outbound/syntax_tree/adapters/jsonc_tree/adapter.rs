//! Zero-copy flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for JSON/JSONC.

use super::constants::BOM;
use super::passes::{canonical, facts, pointer, tokens};
use super::schemas;
use super::types::{
    JsonNode, JsonPoint, JsonTreeInput, JsonTreeStorage, LazyJsonTokens, SourceText,
};
use crate::domain::fields::types::Field;
use crate::domain::syntax::types::JsonDialect;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts,
    NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxToken, TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree::service::{
    slice_tokens_in_span, walk_flat_preorder,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use ryo_parser::{
    FlatNode, ParserServicePort, ParserSessionServicePort as _, ParserSource,
    ParserStorageServicePort as _,
};
use ryo_parser_json::{JsonField, JsonNodeKind, JsonParser, JsonParserStorage, JsoncParser};

/// Local read-only syntax-tree view factory bound to one JSON adapter.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax tree implementation for one parsed JSON file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Construct a borrowed read-only syntax-tree view over `nodes`.
    fn view<'ast>(
        &'ast self,
        nodes: &'ast [FlatNode<JsonNodeKind, JsonField>],
        source: SourceText<'ast>,
        bom: Offset,
        source_len: Offset,
    ) -> Self::View<'ast>;
}

/// Zero-copy flat-preorder JSON/JSONC syntax-tree outbound adapter.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeJsoncTreeAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I: Instruments> SyntaxTreeViewServicePort for SyntaxTreeJsoncTreeAdapter<I> {
    type View<'ast>
        = JsonTreeReader<'ast, I>
    where
        Self: 'ast;

    #[inline]
    fn view<'ast>(
        &'ast self,
        nodes: &'ast [FlatNode<JsonNodeKind, JsonField>],
        source: SourceText<'ast>,
        bom: Offset,
        source_len: Offset,
    ) -> Self::View<'ast> {
        Self::View::from(JsonTreeInput {
            nodes,
            source,
            bom,
            source_len,
            instruments: &self.instruments,
        })
    }
}

impl<I: Instruments> SyntaxTreeJsoncTreeAdapter<I> {
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreeJsoncTreeAdapter<I> {
    type Storage = JsonTreeStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(JsonPoint::Storage.into(), || JsonTreeStorage {
                parser: JsonParser.storage(),
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        String::from("json:jsonc_tree")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = JsonTreeSessionService<'a, I, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable storage.
pub(super) struct JsonTreeSessionService<'a, I, C> {
    /// Owning adapter carrying instruments.
    adapter: &'a SyntaxTreeJsoncTreeAdapter<I>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local flat-node parser storage.
    storage: &'a mut JsonTreeStorage,
}

impl<'a, I, C>
    From<(
        &'a SyntaxTreeJsoncTreeAdapter<I>,
        &'a mut C,
        &'a mut JsonTreeStorage,
    )> for JsonTreeSessionService<'a, I, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeJsoncTreeAdapter<I>,
            &'a mut C,
            &'a mut JsonTreeStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

impl<I, C> JsonTreeSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
{
    /// Parse `body_text` with standalone `parser` and walk the borrowed flat tree without copying.
    fn open_with_parser<P>(
        &mut self,
        parser: &P,
        body_text: &str,
        bom: Offset,
        source_len: Offset,
    ) -> Result<SyntaxAcceptance, WalkError>
    where
        P: ParserServicePort<
                Kind = JsonNodeKind,
                Field = JsonField,
                Storage = JsonParserStorage,
                Extra = (),
            >,
    {
        let walk_result = {
            let mut session = P::Session::from((parser, &mut self.storage.parser));
            let parse_res = self
                .adapter
                .instruments
                .measure(JsonPoint::Parse.into(), || {
                    session.parse(ParserSource::from(body_text))
                });
            match parse_res {
                Ok(parsed) => {
                    let view = self.adapter.view(
                        parsed.tree.as_slice(),
                        SourceText(body_text),
                        bom,
                        source_len,
                    );
                    C::Walk::from((&mut *self.consumer, &view)).run()
                }
                Err(error) => {
                    self.consumer
                        .syntax_diagnostic(schemas::parse_error_span(error, bom));
                    Err(WalkError::Rejected)
                }
            }
        };
        self.storage.parser.reset_storage();
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl<I, C> SyntaxTreeSessionServicePort for JsonTreeSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let dialect = JsonDialect::from(file);
        if dialect == JsonDialect::Unsupported {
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

        match dialect {
            JsonDialect::Strict => self.open_with_parser(&JsonParser, body_text, bom, source_len),
            JsonDialect::Jsonc => self.open_with_parser(&JsoncParser, body_text, bom, source_len),
            JsonDialect::Unsupported => Err(WalkError::Unsupported),
        }
    }
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one flat preorder JSON AST slice.
pub(super) struct JsonTreeReader<'ast, I> {
    /// Borrowed flat preorder AST nodes for this file.
    nodes: &'ast [FlatNode<JsonNodeKind, JsonField>],
    /// Borrowed UTF-8 source text (after optional BOM).
    source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Full source length in bytes (including BOM).
    source_len: Offset,
    /// Worker instrumentation kit.
    instruments: &'ast I,
    /// Lazily scanned lexical tokens and kind bitset built on first token query.
    lazy_tokens: OnceCell<LazyJsonTokens>,
    /// Lazily materialized JSONC comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Reusable per-file scratch buffer for decoding escaped JSON string facts.
    string_scratch: RefCell<String>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<String>,
    /// Lazily built O(N) parent-link table constructed only when `QualifiedName` is queried.
    parent_table: OnceCell<pointer::ParentTable>,
    /// Reusable per-file scratch buffers for O(depth) RFC 6901 JSON Pointer formatting.
    pointer_scratch: RefCell<pointer::PointerScratch>,
}

impl<'ast, I> From<JsonTreeInput<'ast, I>> for JsonTreeReader<'ast, I> {
    fn from(input: JsonTreeInput<'ast, I>) -> Self {
        Self {
            nodes: input.nodes,
            source: input.source,
            bom: input.bom,
            source_len: input.source_len,
            instruments: input.instruments,
            lazy_tokens: OnceCell::new(),
            comments: OnceCell::new(),
            string_scratch: RefCell::new(String::new()),
            expr_key_scratch: RefCell::new(String::new()),
            parent_table: OnceCell::new(),
            pointer_scratch: RefCell::new(pointer::PointerScratch::empty()),
        }
    }
}

impl<I> JsonTreeReader<'_, I> {
    /// Lazily scan lexical tokens and their `KindMask` at most once per file.
    #[inline]
    fn ensure_tokens(&self) -> &LazyJsonTokens {
        self.lazy_tokens
            .get_or_init(|| tokens::scan_tokens(self.source, self.bom))
    }

    /// Lazily build the O(N) parent-link table at most once per file on first `QualifiedName`.
    #[inline]
    fn ensure_parents(&self) -> &pointer::ParentTable {
        self.parent_table
            .get_or_init(|| pointer::ParentTable::build(self.nodes))
    }

    /// Build `NodeFacts` for an already-fetched flat node.
    #[inline]
    fn facts_of(&self, flat: FlatNode<JsonNodeKind, JsonField>) -> NodeFacts {
        NodeFacts {
            kind: schemas::flat_kind_bits(flat.kind()),
            field: schemas::flat_field_code(flat.field()),
            tag: OperatorTag::Absent,
            span: schemas::flat_node_span(flat, self.bom, self.source_len),
        }
    }
}

/// Bound linear-array preorder traversal session pairing `JsonTreeReader` with one engine visitor.
pub(crate) struct JsonPreorderWalkService<'a, T, V> {
    /// Borrowed JSON syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for JsonPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, V> PreorderWalkServicePort for JsonPreorderWalkService<'_, JsonTreeReader<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<JsonNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let nodes = self.tree.nodes;
        walk_flat_preorder(
            nodes.len(),
            |idx| {
                nodes.get(idx).map_or_else(
                    || schemas::flat_kind_bits(JsonNodeKind::JsonText),
                    |flat| schemas::flat_kind_bits(flat.kind()),
                )
            },
            |idx| {
                nodes
                    .get(idx)
                    .map_or(Flag::Raised, |flat| schemas::flat_is_leaf(flat.kind()))
            },
            |idx| {
                nodes.get(idx).map_or(idx.saturating_add(1_usize), |flat| {
                    schemas::u32_to_usize(u32::from(flat.subtree_end()))
                })
            },
            |idx| Ok(JsonNode(schemas::usize_to_u32(idx))),
            |idx, node| {
                nodes
                    .get(idx)
                    .map_or_else(|| self.tree.node(node), |&flat| self.tree.facts_of(flat))
            },
            self.visitor,
        )
    }
}

impl<I: Instruments> SyntaxTreeServicePort for JsonTreeReader<'_, I> {
    type Node = JsonNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = JsonPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        JsonNode(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        if let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) {
            self.facts_of(flat)
        } else {
            NodeFacts {
                kind: schemas::flat_kind_bits(JsonNodeKind::JsonText),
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
        if let Some(flat) = self.nodes.get(schemas::u32_to_usize(node.0)) {
            schemas::flat_is_leaf(flat.kind())
        } else {
            Flag::Raised
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        if let Some(flat) = self.nodes.get(schemas::u32_to_usize(node.0)) {
            schemas::sibling_edges(flat.sibling_position())
        } else {
            SiblingEdges::Neither
        }
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let JsonNode { .. } = node;
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let end_idx = u32::from(flat.subtree_end());
        let mut child = node.0.saturating_add(1_u32);
        while child < end_idx {
            out.push(JsonNode(child));
            let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            child = u32::from(child_flat.subtree_end());
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if let FieldChild::Single(child) = self.field_child(node, field) {
            out.push(child);
        }
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return FieldChild::Absent;
        };
        let name_code = FieldCode::from(Field::Name);
        let value_code = FieldCode::from(Field::Value);
        let end_idx = u32::from(flat.subtree_end());
        match flat.kind() {
            JsonNodeKind::JsonText if field == value_code => {
                if end_idx > 1_u32 {
                    FieldChild::Single(JsonNode(1_u32))
                } else {
                    FieldChild::Absent
                }
            }
            JsonNodeKind::Member if field == name_code => {
                FieldChild::Single(JsonNode(node.0.saturating_add(1_u32)))
            }
            JsonNodeKind::Member if field == value_code => {
                let val_idx = node.0.saturating_add(2_u32);
                if val_idx < end_idx {
                    FieldChild::Single(JsonNode(val_idx))
                } else {
                    FieldChild::Absent
                }
            }
            JsonNodeKind::JsonText
            | JsonNodeKind::Object
            | JsonNodeKind::Member
            | JsonNodeKind::Array
            | JsonNodeKind::String
            | JsonNodeKind::EscapedString
            | JsonNodeKind::Number
            | JsonNodeKind::Boolean
            | JsonNodeKind::Null => FieldChild::Absent,
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let lazy = self.ensure_tokens();
        tokens::direct_tokens(
            self.nodes,
            node,
            &lazy.tokens,
            self.bom,
            self.source_len,
            selection,
            out,
        );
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
                    facts::node_local_fact(self.nodes, node, self.source, property)
                        .unwrap_or(SyntaxValue::Absent),
                )
            }
            SyntaxProperty::QualifiedName => {
                match pointer::with_pointer(
                    self.nodes,
                    self.ensure_parents(),
                    node,
                    self.source,
                    &self.pointer_scratch,
                    |ptr| SyntaxValue::Text(ptr.into()),
                ) {
                    pointer::PointerLookup::Found(value) => Ok(value),
                    pointer::PointerLookup::Absent => Ok(SyntaxValue::Absent),
                }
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

    #[inline]
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        if property == SyntaxProperty::StaticName {
            return Ok(facts::with_static_name_bytes(
                self.nodes,
                node,
                self.source,
                &self.string_scratch,
                inspect,
            ));
        }
        if property == SyntaxProperty::StringDecoded {
            return Ok(facts::with_string_decoded_bytes(
                self.nodes,
                node,
                self.source,
                &self.string_scratch,
                inspect,
            ));
        }
        if property == SyntaxProperty::NumericDigits {
            return Ok(facts::with_numeric_digits_bytes(
                self.nodes,
                node,
                self.source,
                inspect,
            ));
        }
        if property == SyntaxProperty::ExpressionKey {
            return Ok(canonical::with_expression_key_bytes(
                self.nodes,
                node,
                self.source,
                &self.expr_key_scratch,
                inspect,
            ));
        }
        if property == SyntaxProperty::QualifiedName {
            return Ok(
                match pointer::with_pointer(
                    self.nodes,
                    self.ensure_parents(),
                    node,
                    self.source,
                    &self.pointer_scratch,
                    |ptr| inspect(ptr.as_bytes()),
                ) {
                    pointer::PointerLookup::Found(value) => FactBytesMatch::Found(value),
                    pointer::PointerLookup::Absent => FactBytesMatch::Absent,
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

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        let owner_span = schemas::node_span(self.nodes, owner, self.bom, self.source_len);
        if token.span.start < owner_span.start || token.span.end > owner_span.end {
            return Ok(SyntaxValue::Absent);
        }
        if property == SyntaxProperty::StaticName {
            let shift = schemas::u32_to_usize(u32::from(self.bom));
            let start = schemas::u32_to_usize(u32::from(token.span.start)).saturating_sub(shift);
            let end = schemas::u32_to_usize(u32::from(token.span.end)).saturating_sub(shift);
            let text_val = if let Some(text) = self.source.0.get(start..end) {
                SyntaxValue::Text(text.into())
            } else {
                SyntaxValue::Absent
            };
            Ok(text_val)
        } else {
            Err(WalkError::Unsupported)
        }
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.ensure_tokens().token_kinds[kind]
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        if let Some(flat) = self.nodes.get(schemas::u32_to_usize(node.0)) {
            schemas::flat_kind_bits(flat.kind())
        } else {
            schemas::flat_kind_bits(JsonNodeKind::JsonText)
        }
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        let lazy = self.ensure_tokens();
        let target = if span.start < span.end {
            span
        } else {
            schemas::node_span(self.nodes, node, self.bom, self.source_len)
        };
        slice_tokens_in_span(&lazy.tokens, target, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let lazy = self.ensure_tokens();
        for &tok in &lazy.tokens {
            if selection.accepts(tok.kind, tok.significance) == Flag::Raised {
                out.push(tok);
            }
        }
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            self.instruments.measure(JsonPoint::Comments.into(), || {
                tokens::collect_comments(self.source, self.bom)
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
        let JsonNode { .. } = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let JsonNode { .. } = node;
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => NodeLookup::Absent,
        }
    }

    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        ancestors.clear();
        self.semantic_edge(node, edge)
    }

    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        let JsonNode { .. } = node;
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => Flag::Lowered,
        }
    }
}
