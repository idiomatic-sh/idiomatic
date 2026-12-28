//! Pure-Rust iterative flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for YAML 1.2 backed by `ryo_parser_yaml`.

use super::passes::{expr_key, facts, pointer, tokens, walk::TsYamlPreorderWalkService};
use super::schemas;
use super::types::{
    CommentScratch, FactMiss, FlatYamlNode, SourceText, TsYamlPoint, TsYamlStorage,
    TsYamlTreeInput, YamlNode,
};
use crate::domain::fields::types::Field;
use crate::domain::syntax::types::YamlFileRecognition;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, KindMask,
    NodeFacts, NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxToken, TokenKindMasks, TokenSelection,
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
use ryo_parser::{ParseError, ParserSessionServicePort as _, ParserSource};
use ryo_parser_yaml::{
    YamlBlockScalarInfo, YamlCommentSpan, YamlField, YamlNodeFlagEntry, YamlParser, YamlSession,
    YamlTokenPresence,
};

/// Local read-only syntax-tree view factory bound to one YAML adapter.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax tree implementation for one parsed YAML file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Construct a borrowed read-only syntax-tree view over validated flat nodes.
    fn view<'ast>(&'ast self, input: TsYamlTreeInput<'ast, Self::Kit>) -> Self::View<'ast>;

    /// Worker instrumentation type carried by this adapter.
    type Kit: Instruments;
}

/// Flat-preorder YAML 1.2 syntax-tree outbound adapter.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeTsYamlAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I: Instruments> SyntaxTreeTsYamlAdapter<I> {
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreeTsYamlAdapter<I> {
    type Storage = TsYamlStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TsYamlPoint::Storage.into(), schemas::new_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        facts::capabilities()
    }

    fn provider_identity(&self) -> String {
        String::from("yaml:ts_yaml")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TsYamlSessionService<'a, I, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable flat-node storage.
pub(super) struct TsYamlSessionService<'a, I, C> {
    /// Owning adapter carrying instruments.
    adapter: &'a SyntaxTreeTsYamlAdapter<I>,
    /// Downstream engine consumer walking the borrowed flat tree.
    consumer: &'a mut C,
    /// Reusable worker-local parser, comments, and diagnostics buffers.
    storage: &'a mut TsYamlStorage,
}

impl<I: Instruments> SyntaxTreeViewServicePort for SyntaxTreeTsYamlAdapter<I> {
    type Kit = I;
    type View<'ast>
        = TsYamlTreeService<'ast, I>
    where
        Self: 'ast;

    #[inline]
    fn view<'ast>(&'ast self, input: TsYamlTreeInput<'ast, I>) -> Self::View<'ast> {
        Self::View::from(input)
    }
}

impl<'a, I, C>
    From<(
        &'a SyntaxTreeTsYamlAdapter<I>,
        &'a mut C,
        &'a mut TsYamlStorage,
    )> for TsYamlSessionService<'a, I, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeTsYamlAdapter<I>,
            &'a mut C,
            &'a mut TsYamlStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

impl<I, C> SyntaxTreeSessionServicePort for TsYamlSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
{
    fn open_tree(
        &mut self,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        if YamlFileRecognition::from(file) == YamlFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let bytes = <&[u8]>::from(source);
        let Offset { .. } = schemas::validate_source_len(bytes.len())?;
        let Ok(full_text) = str::from_utf8(bytes) else {
            return Err(WalkError::Rejected);
        };

        schemas::reset_storage(self.storage);
        let parse_res = self
            .adapter
            .instruments
            .measure(TsYamlPoint::Parse.into(), || {
                let mut session = YamlSession::from((&YamlParser, &mut self.storage.parser));
                session
                    .parse(ParserSource::from(full_text))
                    .map(|parsed| parsed.extra)
            });
        if let Err(err) = parse_res {
            match err {
                ParseError::Syntax { start, end, .. } => {
                    self.storage.diagnostics.push(ByteSpan {
                        start: Offset::from(start),
                        end: Offset::from(end),
                    });
                    for span in &self.storage.diagnostics {
                        self.consumer.syntax_diagnostic(*span);
                    }
                    schemas::reset_storage(self.storage);
                    return Err(WalkError::Rejected);
                }
                ParseError::SourceTooLarge { .. }
                | ParseError::NodeIndexOverflow { .. }
                | ParseError::UnbalancedBuilderFrame { .. }
                | ParseError::UnclosedBuilderFrames { .. }
                | ParseError::EmptyTree
                | ParseError::InvalidTree(_) => {
                    schemas::reset_storage(self.storage);
                    return Err(WalkError::Library);
                }
            }
        }

        let walk_result = {
            let parsed = self.storage.parser.view();
            let input = TsYamlTreeInput {
                nodes: parsed.tree.as_slice(),
                node_flags: parsed.node_flags,
                node_flag_bits: parsed.node_flag_bits,
                block_scalars: parsed.block_scalars,
                comment_spans: parsed.comment_spans,
                present_tokens: parsed.present_tokens,
                source: SourceText(full_text),
                instruments: &self.adapter.instruments,
                comments: &mut self.storage.comments,
            };
            let view = self.adapter.view(input);
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        schemas::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one validated flat preorder YAML AST slice.
pub(super) struct TsYamlTreeService<'ast, I> {
    /// Borrowed validated flat preorder AST nodes for this file.
    nodes: &'ast [FlatYamlNode],
    /// Sparse sorted per-node scalar/document auxiliary flags (`Plain` omitted).
    node_flags: &'ast [YamlNodeFlagEntry],
    /// Dense 1-bit-per-node auxiliary flag bitset for O(1) scalar decode gating.
    node_flag_bits: &'ast [u64],
    /// Precomputed block-scalar metadata sorted by `node_index`.
    block_scalars: &'ast [YamlBlockScalarInfo],
    /// Sorted `#` comment spans captured during scanning.
    comment_spans: &'ast [YamlCommentSpan],
    /// Compact 4-byte bitset of YAML 1.2 lexical tokens observed during parsing.
    present_tokens: YamlTokenPresence,
    /// Exact vocabulary `KindMask` of lexical tokens present in this file (computed in O(1), zero heap).
    token_kinds: KindMask,
    /// Borrowed UTF-8 YAML source text.
    source: SourceText<'ast>,
    /// Exclusive worker instrumentation kit.
    instruments: &'ast I,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized `#` comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily precomputed O(N) parent-linked RFC 6901 JSON Pointer table.
    pointers: OnceCell<Result<pointer::PointerTable, pointer::PointerInvariantError>>,
    /// Reusable per-file scratch buffer for decoding escaped, folded, or block YAML scalar facts.
    fact_scratch: RefCell<String>,
    /// Reusable per-file scratch buffers for iterative `ExpressionKey` canonicalization.
    expr_scratch: RefCell<expr_key::ExprKeyScratch>,
}

impl<'ast, I> From<TsYamlTreeInput<'ast, I>> for TsYamlTreeService<'ast, I> {
    fn from(input: TsYamlTreeInput<'ast, I>) -> Self {
        Self {
            nodes: input.nodes,
            node_flags: input.node_flags,
            node_flag_bits: input.node_flag_bits,
            block_scalars: input.block_scalars,
            comment_spans: input.comment_spans,
            present_tokens: input.present_tokens,
            token_kinds: tokens::token_kind_mask(input.present_tokens),
            source: input.source,
            instruments: input.instruments,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            pointers: OnceCell::new(),
            fact_scratch: RefCell::new(String::new()),
            expr_scratch: RefCell::new(expr_key::ExprKeyScratch::empty()),
        }
    }
}

impl<'ast, I: Instruments> TsYamlTreeService<'ast, I> {
    /// Borrow the flat preorder YAML AST node slice.
    #[inline]
    pub(super) const fn nodes(&self) -> &'ast [FlatYamlNode] {
        self.nodes
    }

    /// Build `NodeFacts` for an already-fetched `FlatYamlNode`.
    #[inline]
    pub(super) fn facts_of(flat: FlatYamlNode) -> NodeFacts {
        NodeFacts {
            kind: schemas::flat_kind_bits(flat.kind()),
            field: schemas::flat_field_code(flat.field()),
            tag: OperatorTag::Absent,
            span: schemas::flat_node_span(flat),
        }
    }

    /// Build a zero-copy [`tokens::TokenView`] over this file's flat AST and metadata.
    #[inline]
    const fn token_view(&self) -> tokens::TokenView<'ast> {
        tokens::TokenView {
            nodes: self.nodes,
            node_flags: self.node_flags,
            comments: self.comment_spans,
            source: self.source,
            present: self.present_tokens,
        }
    }

    /// Obtain or lazily build the O(N) parent-linked RFC 6901 JSON Pointer table once per file.
    #[inline]
    fn pointer_table(&self) -> Result<&pointer::PointerTable, WalkError> {
        let built = self.pointers.get_or_init(|| {
            self.instruments.measure(TsYamlPoint::Pointer.into(), || {
                pointer::PointerTable::build(
                    self.nodes,
                    self.node_flag_bits,
                    self.block_scalars,
                    self.source,
                )
            })
        });
        match built {
            Ok(table) => Ok(table),
            Err(pointer::PointerInvariantError) => Err(WalkError::Library),
        }
    }
}

impl<I: Instruments> SyntaxTreeServicePort for TsYamlTreeService<'_, I> {
    type Node = YamlNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TsYamlPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        YamlNode(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        Self::facts_of(schemas::require_node(self.nodes, node))
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        schemas::flat_kind_bits(schemas::require_node(self.nodes, node).kind())
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::flat_is_leaf(schemas::require_node(self.nodes, node).kind())
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        schemas::sibling_position_to_edges(
            schemas::require_node(self.nodes, node).sibling_position(),
        )
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let YamlNode { .. } = node;
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let flat = schemas::require_node(self.nodes, node);
        let Some(mut child) = node.0.checked_add(1_u32) else {
            return;
        };
        let end = u32::from(flat.subtree_end());
        while child < end {
            out.push(YamlNode(child));
            child = u32::from(schemas::require_node(self.nodes, YamlNode(child)).subtree_end());
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if let FieldChild::Single(child) = self.field_child(node, field) {
            out.push(child);
        }
    }

    #[inline]
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let target = if field == FieldCode::from(Field::Key) {
            YamlField::Key
        } else if field == FieldCode::from(Field::Value) {
            YamlField::Value
        } else {
            return FieldChild::Absent;
        };
        schemas::pair_field_child(self.nodes, node.0, target)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        tokens::direct_tokens(self.token_view(), node, selection, out);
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
            | SyntaxProperty::ExpressionPure => match facts::node_local_fact(
                self.nodes,
                self.node_flag_bits,
                self.block_scalars,
                node,
                self.source,
                property,
                &self.expr_scratch,
            ) {
                Ok(value) => Ok(value),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(SyntaxValue::Absent),
                Err(FactMiss::Invariant) => Err(WalkError::Library),
            },
            SyntaxProperty::QualifiedName => {
                let table = self.pointer_table()?;
                let Ok(lookup) = table.with_pointer(node, |ptr| SyntaxValue::Text(ptr.into()))
                else {
                    return Err(WalkError::Library);
                };
                Ok(match lookup {
                    pointer::PointerLookup::Found(value) => value,
                    pointer::PointerLookup::Absent | pointer::PointerLookup::Unrepresentable => {
                        SyntaxValue::Absent
                    }
                })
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
            return facts::with_static_name_bytes(
                self.nodes,
                self.node_flag_bits,
                self.block_scalars,
                node,
                self.source,
                &self.fact_scratch,
                inspect,
            );
        }
        if property == SyntaxProperty::StringDecoded {
            return facts::with_string_decoded_bytes(
                self.nodes,
                self.node_flag_bits,
                self.block_scalars,
                node,
                self.source,
                &self.fact_scratch,
                inspect,
            );
        }
        if property == SyntaxProperty::NumericDigits {
            return match facts::numeric_digits_str(self.nodes, node, self.source) {
                Ok(text) => Ok(FactBytesMatch::Found(inspect(text.as_bytes()))),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(FactBytesMatch::Absent),
                Err(FactMiss::Invariant) => Err(WalkError::Library),
            };
        }
        if property == SyntaxProperty::ExpressionKey {
            return match expr_key::with_expression_key_bytes(
                self.nodes,
                self.node_flag_bits,
                self.block_scalars,
                node.0,
                self.source,
                &self.expr_scratch,
                inspect,
            ) {
                Ok(matched) => Ok(matched),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(FactBytesMatch::Absent),
                Err(FactMiss::Invariant) => Err(WalkError::Library),
            };
        }
        if property == SyntaxProperty::QualifiedName {
            let table = self.pointer_table()?;
            let Ok(lookup) = table.with_pointer(node, |ptr| inspect(ptr.as_bytes())) else {
                return Err(WalkError::Library);
            };
            return Ok(match lookup {
                pointer::PointerLookup::Found(value) => FactBytesMatch::Found(value),
                pointer::PointerLookup::Absent | pointer::PointerLookup::Unrepresentable => {
                    FactBytesMatch::Absent
                }
            });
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
        let owner_span = schemas::node_span(self.nodes, owner);
        if token.span.start < owner_span.start || token.span.end > owner_span.end {
            return Ok(SyntaxValue::Absent);
        }
        if property == SyntaxProperty::StaticName {
            let start = schemas::u32_to_usize(u32::from(token.span.start));
            let end = schemas::u32_to_usize(u32::from(token.span.end));
            Ok(match self.source.0.get(start..end) {
                Some(text) => SyntaxValue::Text(text.into()),
                None => SyntaxValue::Absent,
            })
        } else {
            Err(WalkError::Unsupported)
        }
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.token_kinds[kind]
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
        } else {
            schemas::node_span(self.nodes, node)
        };
        tokens::span_tokens(self.token_view(), node, target, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        tokens::file_tokens(self.token_view(), selection, out);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            let mut slot = self.comments_scratch.borrow_mut();
            match core::mem::replace(&mut *slot, CommentScratch::Taken) {
                CommentScratch::Available(buf) => {
                    self.instruments.measure(TsYamlPoint::Comments.into(), || {
                        tokens::collect_comments_into(self.comment_spans, self.source, buf);
                    });
                    schemas::freeze_comments(buf)
                }
                CommentScratch::Taken => &[],
            }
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
        let YamlNode { .. } = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let YamlNode { .. } = node;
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
        let YamlNode { .. } = node;
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => Flag::Lowered,
        }
    }
}
