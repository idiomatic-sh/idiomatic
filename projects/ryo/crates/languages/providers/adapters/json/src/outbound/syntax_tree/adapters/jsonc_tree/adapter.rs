//! Zero-copy flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for JSON/JSONC.

use super::constants::{BOM, EMPTY_TEXT, PROVIDER_IDENTITY};
use super::passes::facts::BorrowedFact;
use super::passes::pointer::{ParentTable, PointerLookup, PointerScratch};
use super::passes::{canonical, facts, tokens};
use super::schemas;
use super::types::{
    JsonNode, JsonPoint, JsonTextBuf, JsonTreeInput, JsonTreeStorage, JsonViewSpec, LazyJsonTokens,
    SourceText,
};
use crate::domain::syntax::types::JsonDialect;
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
    TokenSelection, WalkDecision,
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
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort as _;
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::types::{FlatNode, ParserSource};
use ryo_parser_json::{Field, NodeKind, Storage};

/// Internal view-binding contract mapping `JsonTreeSessionService` to its borrowed `SyntaxTreeServicePort`.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed JSON file.
    type View<'v>: SyntaxTreeServicePort
    where
        'a: 'v;

    /// Build a borrowed read-only syntax tree over `spec`.
    fn view<'v>(&self, spec: JsonViewSpec<'v>) -> Self::View<'v>
    where
        'a: 'v;
}

/// Zero-copy flat-preorder JSON/JSONC syntax-tree outbound adapter.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeJsoncTreeAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I: Instruments> SyntaxTreeJsoncTreeAdapter<I> {
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreeJsoncTreeAdapter<I> {
    type Storage = JsonTreeStorage;
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = JsonTreeSessionService<'a, I, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(JsonPoint::Storage.into(), || JsonTreeStorage {
                parser: Storage::empty(),
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(JsonPoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments
            .measure(JsonPoint::ProviderIdentity.into(), || {
                NameText::from(PROVIDER_IDENTITY)
            })
    }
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
        TreeSessionContext<'a, C, JsonTreeStorage>,
    )> for JsonTreeSessionService<'a, I, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeJsoncTreeAdapter<I>,
            TreeSessionContext<'a, C, JsonTreeStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

impl<'a, I: Instruments, C> SyntaxTreeViewServicePort<'a> for JsonTreeSessionService<'a, I, C> {
    type View<'v>
        = JsonTreeService<'v, I>
    where
        'a: 'v;

    fn view<'v>(&self, spec: JsonViewSpec<'v>) -> Self::View<'v>
    where
        'a: 'v,
    {
        Self::View::from(JsonTreeInput {
            nodes: spec.nodes,
            source: spec.source,
            bom: spec.bom,
            source_len: spec.source_len,
            instruments: &self.adapter.instruments,
        })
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
            Some(stripped) => (SourceText(stripped), Offset::from(3_u32)),
            None => (SourceText(full_text), Offset::from(0_u32)),
        };

        let mut local_storage = core::mem::replace(
            &mut *self.storage,
            JsonTreeStorage {
                parser: Storage::empty(),
            },
        );
        let validator = self.consumer.flat_tree_validator();
        let parser_source = ParserSource::from(body_text.0);
        let walk_result = match dialect {
            JsonDialect::Strict => {
                let res = self
                    .adapter
                    .instruments
                    .measure(JsonPoint::Parse.into(), || {
                        let parsed = local_storage.parser.parse_strict(parser_source)?;
                        validator
                            .validate_flat_tree(parsed.tree, parser_source)
                            .map_err(ParseError::InvalidTree)?;
                        Ok(parsed)
                    });
                match res {
                    Ok(parsed) => {
                        let view = self.view(JsonViewSpec {
                            nodes: parsed.tree.nodes,
                            source: body_text,
                            bom,
                            source_len,
                        });
                        C::Walk::from((&mut *self.consumer, &view)).run()
                    }
                    Err(ParseError::InvalidTree(_)) => Err(WalkError::Library),
                    Err(error) => {
                        self.consumer
                            .syntax_diagnostic(schemas::parse_error_span(error, bom));
                        Err(WalkError::Rejected)
                    }
                }
            }
            JsonDialect::Jsonc => {
                let res = self
                    .adapter
                    .instruments
                    .measure(JsonPoint::Parse.into(), || {
                        let parsed = local_storage.parser.parse_jsonc(parser_source)?;
                        validator
                            .validate_flat_tree(parsed.tree, parser_source)
                            .map_err(ParseError::InvalidTree)?;
                        Ok(parsed)
                    });
                match res {
                    Ok(parsed) => {
                        let view = self.view(JsonViewSpec {
                            nodes: parsed.tree.nodes,
                            source: body_text,
                            bom,
                            source_len,
                        });
                        C::Walk::from((&mut *self.consumer, &view)).run()
                    }
                    Err(ParseError::InvalidTree(_)) => Err(WalkError::Library),
                    Err(error) => {
                        self.consumer
                            .syntax_diagnostic(schemas::parse_error_span(error, bom));
                        Err(WalkError::Rejected)
                    }
                }
            }
            JsonDialect::Unsupported => Err(WalkError::Unsupported),
        };
        *self.storage = local_storage;
        self.storage.parser.reset_storage();
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one flat preorder JSON AST slice.
pub(super) struct JsonTreeService<'ast, I> {
    /// Borrowed flat preorder AST nodes for this file.
    nodes: &'ast [FlatNode<NodeKind, Field>],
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
    string_scratch: RefCell<JsonTextBuf>,
    /// Reusable per-file scratch buffer for canonical `ExpressionKey` formatting.
    expr_key_scratch: RefCell<JsonTextBuf>,
    /// Lazily built O(N) parent-link table constructed only when `QualifiedName` is queried.
    parent_table: OnceCell<ParentTable>,
    /// Reusable per-file scratch buffers for O(depth) RFC 6901 JSON Pointer formatting.
    pointer_scratch: RefCell<PointerScratch>,
}

impl<'ast, I> From<JsonTreeInput<'ast, I>> for JsonTreeService<'ast, I> {
    fn from(input: JsonTreeInput<'ast, I>) -> Self {
        Self {
            nodes: input.nodes,
            source: input.source,
            bom: input.bom,
            source_len: input.source_len,
            instruments: input.instruments,
            lazy_tokens: OnceCell::new(),
            comments: OnceCell::new(),
            string_scratch: RefCell::new(JsonTextBuf(String::new())),
            expr_key_scratch: RefCell::new(JsonTextBuf(String::new())),
            parent_table: OnceCell::new(),
            pointer_scratch: RefCell::new(PointerScratch::empty()),
        }
    }
}

impl<I> JsonTreeService<'_, I> {
    /// Lazily scan lexical tokens and their `KindMask` at most once per file.
    #[inline]
    fn ensure_tokens(&self) -> &LazyJsonTokens {
        self.lazy_tokens
            .get_or_init(|| tokens::scan_tokens(self.source, self.bom))
    }

    /// Lazily build the O(N) parent-link table at most once per file on first `QualifiedName`.
    #[inline]
    fn ensure_parents(&self) -> &ParentTable {
        self.parent_table
            .get_or_init(|| ParentTable::build(self.nodes))
    }
}

/// Bound linear-array preorder traversal session pairing `JsonTreeService` with one engine visitor.
pub(super) struct JsonPreorderWalkService<'a, T, V> {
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

impl<I, V> PreorderWalkServicePort for JsonPreorderWalkService<'_, JsonTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<JsonNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let (nodes, bom, source_len) = (self.tree.nodes, self.tree.bom, self.tree.source_len);
        let (mut leaves, mut struct_depth, mut idx) =
            (Vec::with_capacity(64_usize), 0_usize, 0_usize);
        while idx < nodes.len() || !leaves.is_empty() {
            if let Some(&(end, _, _)) = leaves.last()
                && end <= idx
            {
                if let Some((_, node, structural)) = leaves.pop() {
                    if structural == Flag::Raised {
                        struct_depth = struct_depth.saturating_sub(1_usize);
                    }
                    self.visitor.leave(node);
                }
                continue;
            }
            let Some(&flat) = nodes.get(idx) else { break };
            let kind = schemas::flat_kind_bits(flat.kind);
            let leaf = schemas::flat_is_leaf(flat.kind);
            let end = schemas::u32_to_usize(u32::from(flat.subtree_end))
                .clamp(idx.saturating_add(1_usize), nodes.len());
            let interest = if struct_depth > 0_usize {
                self.visitor.structural_interest(kind)
            } else {
                self.visitor.interest(kind)
            };
            idx = match interest {
                NodeInterest::SkipSubtree => end,
                NodeInterest::DescendOnly => {
                    if leaf == Flag::Lowered {
                        idx.saturating_add(1_usize)
                    } else {
                        end
                    }
                }
                NodeInterest::AncestorsOnly if leaf == Flag::Raised => end,
                NodeInterest::Visit if leaf == Flag::Raised => {
                    let node = JsonNode(schemas::usize_to_u32(idx));
                    self.visitor
                        .visit_leaf(node, facts::flat_node_facts(flat, bom, source_len))?;
                    end
                }
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let node = JsonNode(schemas::usize_to_u32(idx));
                    let dec = if interest == NodeInterest::AncestorsOnly {
                        self.visitor.enter_ancestor(node, kind)?
                    } else {
                        self.visitor
                            .enter(node, facts::flat_node_facts(flat, bom, source_len))?
                    };
                    match dec {
                        WalkDecision::Descend => {
                            leaves.push((end, node, Flag::Lowered));
                            idx.saturating_add(1_usize)
                        }
                        WalkDecision::DescendStructuralOnly => {
                            struct_depth = struct_depth.saturating_add(1_usize);
                            leaves.push((end, node, Flag::Raised));
                            idx.saturating_add(1_usize)
                        }
                        WalkDecision::SkipSubtree => end,
                    }
                }
            };
        }
        Ok(())
    }
}

impl<I: Instruments> SyntaxTreeServicePort for JsonTreeService<'_, I> {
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
            facts::flat_node_facts(flat, self.bom, self.source_len)
        } else {
            NodeFacts {
                kind: schemas::flat_kind_bits(NodeKind::JsonText),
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
            schemas::flat_is_leaf(flat.kind)
        } else {
            Flag::Raised
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        if let Some(flat) = self.nodes.get(schemas::u32_to_usize(node.0)) {
            schemas::sibling_edges(flat.sibling_position)
        } else {
            SiblingEdges::Neither
        }
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let JsonNode { .. } = node;
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        facts::push_children(self.nodes, node, &mut out.0);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        if let FieldChild::Single(child) = self.field_child(node, field) {
            out.0.push(child);
        }
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        facts::find_field_child(self.nodes, node, field)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let lazy = self.ensure_tokens();
        tokens::direct_tokens(
            self.nodes,
            node,
            &lazy.tokens,
            self.bom,
            self.source_len,
            selection,
            &mut out.0,
        );
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        if property == SyntaxProperty::ExpressionKey {
            return Ok(canonical::expression_key(self.nodes, node, self.source)
                .unwrap_or(SyntaxValue::Absent));
        }
        if property == SyntaxProperty::QualifiedName {
            if self.nodes.get(schemas::u32_to_usize(node.0)).is_none() {
                return Ok(SyntaxValue::Absent);
            }
            if node.0 == 0_u32 {
                return Ok(SyntaxValue::Text(EMPTY_TEXT.into()));
            }
            let mut local = core::mem::replace(
                &mut *self.pointer_scratch.borrow_mut(),
                PointerScratch::empty(),
            );
            let value =
                match local.fill_pointer(self.nodes, self.ensure_parents(), node, self.source) {
                    PointerLookup::Found => SyntaxValue::Text(local.as_text().0.into()),
                    PointerLookup::Absent => SyntaxValue::Absent,
                };
            local.restore_into(&mut self.pointer_scratch.borrow_mut());
            return Ok(value);
        }
        Ok(
            facts::node_local_fact(self.nodes, node, self.source, property)
                .unwrap_or(SyntaxValue::Absent),
        )
    }

    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if matches!(
            property,
            SyntaxProperty::StaticName
                | SyntaxProperty::StringDecoded
                | SyntaxProperty::NumericDigits
        ) {
            let lookup = if property == SyntaxProperty::StaticName {
                facts::static_name_lookup(self.nodes, node, self.source)
            } else if property == SyntaxProperty::StringDecoded {
                facts::string_decoded_lookup(self.nodes, node, self.source)
            } else {
                facts::numeric_digits_lookup(self.nodes, node, self.source)
            };
            return Ok(match lookup {
                BorrowedFact::Absent => SyntaxFactBytes::Absent,
                BorrowedFact::Direct(text) => {
                    SyntaxFactBytes::Borrowed(ByteSlice::from(text.0.as_bytes()))
                }
                BorrowedFact::Escaped(inner) => {
                    let mut buf =
                        JsonTextBuf(core::mem::take(&mut self.string_scratch.borrow_mut().0));
                    buf.0.clear();
                    facts::decode_json_string_into(inner, &mut buf);
                    let result = SyntaxFactBytes::from(buf.0.as_str());
                    canonical::restore_text_buf(buf, &mut self.string_scratch.borrow_mut());
                    result
                }
            });
        }
        if property == SyntaxProperty::ExpressionKey {
            let mut buf = JsonTextBuf(core::mem::take(&mut self.expr_key_scratch.borrow_mut().0));
            buf.0.clear();
            let outcome =
                match canonical::write_expression_key(self.nodes, node, self.source, &mut buf) {
                    Ok(()) => SyntaxFactBytes::from(buf.0.as_str()),
                    Err(_) => SyntaxFactBytes::Absent,
                };
            canonical::restore_text_buf(buf, &mut self.expr_key_scratch.borrow_mut());
            return Ok(outcome);
        }
        if property == SyntaxProperty::QualifiedName {
            if self.nodes.get(schemas::u32_to_usize(node.0)).is_none() {
                return Ok(SyntaxFactBytes::Absent);
            }
            if node.0 == 0_u32 {
                return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                    EMPTY_TEXT.as_bytes(),
                )));
            }
            let mut local = core::mem::replace(
                &mut *self.pointer_scratch.borrow_mut(),
                PointerScratch::empty(),
            );
            let outcome =
                match local.fill_pointer(self.nodes, self.ensure_parents(), node, self.source) {
                    PointerLookup::Found => SyntaxFactBytes::from(local.as_text().0),
                    PointerLookup::Absent => SyntaxFactBytes::Absent,
                };
            local.restore_into(&mut self.pointer_scratch.borrow_mut());
            return Ok(outcome);
        }
        match self.fact(node, property)? {
            SyntaxValue::Text(text) => Ok(SyntaxFactBytes::Text(text)),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Ok(SyntaxFactBytes::Absent),
        }
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        facts::token_fact_value(
            self.nodes,
            owner,
            token,
            self.source,
            self.bom,
            self.source_len,
            property,
        )
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.ensure_tokens().token_kinds[kind]
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        if let Some(flat) = self.nodes.get(schemas::u32_to_usize(node.0)) {
            schemas::flat_kind_bits(flat.kind)
        } else {
            schemas::flat_kind_bits(NodeKind::JsonText)
        }
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        let tokens = &self.ensure_tokens().tokens;
        tokens::push_span_tokens(
            self.nodes,
            node,
            tokens,
            span,
            self.bom,
            self.source_len,
            selection,
            &mut out.0,
        );
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        tokens::push_file_tokens(&self.ensure_tokens().tokens, selection, &mut out.0);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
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
        ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        ancestors.0.clear();
        self.semantic_edge(node, edge)
    }

    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        let JsonNode { .. } = node;
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => Flag::Lowered,
        }
    }
}
