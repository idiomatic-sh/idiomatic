//! Flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `oxc-yaml-parser`.

use super::constants::BOM;
use super::passes::{facts, lower, pointer, tokens, walk::TsYamlPreorderWalkService};
use super::schemas;
use super::types::{
    BlockScalarInfo, CommentScratch, CommentSpan, FactMiss, FlatField, FlatKind, FlatYamlNode,
    LazyYamlTokens, SourceText, TsYamlPoint, TsYamlStorage, TsYamlTreeInput, YamlNode,
};
use crate::domain::fields::types::Field;
use crate::domain::syntax::types::YamlFileRecognition;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use oxc_yaml_parser::Parser;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FactBytesMatch, FieldChild, NodeFacts, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenKindMasks,
    TokenSelection,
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

/// Local read-only syntax-tree view factory bound to one YAML adapter.
trait SyntaxTreeViewServicePort {
    /// Borrowed read-only syntax tree implementation for one parsed YAML file.
    type View<'ast>: SyntaxTreeServicePort
    where
        Self: 'ast;

    /// Construct a borrowed read-only syntax-tree view over lowered flat nodes.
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
    /// Reusable worker-local parser arena and flat node buffers.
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

impl<I, C> TsYamlSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
{
    /// Parse `body_text` with `oxc_yaml_parser` and iteratively lower into `self.storage`.
    fn parse_and_lower(
        &mut self,
        body_text: &str,
        bom: Offset,
    ) -> Result<(), Result<ByteSpan, WalkError>> {
        let outcome = {
            let allocator = schemas::ensure_allocator(&mut self.storage.allocator).map_err(Err)?;
            match Parser::new(allocator, body_text).parse() {
                Ok(root) => {
                    lower::lower_root_into(body_text, &root, &mut self.storage.flat);
                    Ok(())
                }
                Err(err) => Err(Ok(ByteSpan {
                    start: schemas::u32_to_offset(err.span.start, bom),
                    end: schemas::u32_to_offset(err.span.end, bom),
                })),
            }
        };
        schemas::reset_allocator(&mut self.storage.allocator);
        outcome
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
        let source_len = schemas::validate_source_len(bytes.len())?;
        let Ok(full_text) = str::from_utf8(bytes) else {
            return Err(WalkError::Rejected);
        };
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let Ok(bom_len) = u32::try_from(full_text.len().saturating_sub(body_text.len())) else {
            return Err(WalkError::Library);
        };
        let bom = Offset::from(bom_len);

        schemas::reset_storage(self.storage);
        let parse_res = self
            .adapter
            .instruments
            .measure(TsYamlPoint::Parse.into(), || {
                self.parse_and_lower(body_text, bom)
            });
        if let Err(err_res) = parse_res {
            let err_span = match err_res {
                Ok(span) => span,
                Err(err) => {
                    schemas::reset_storage(self.storage);
                    return Err(err);
                }
            };
            self.storage.diagnostics.push(err_span);
            for span in &self.storage.diagnostics {
                self.consumer.syntax_diagnostic(*span);
            }
            schemas::reset_storage(self.storage);
            return Err(WalkError::Rejected);
        }

        let walk_result = {
            let input = TsYamlTreeInput {
                nodes: &self.storage.flat.nodes,
                block_scalars: &self.storage.flat.block_scalars,
                comment_spans: &self.storage.flat.comment_spans,
                source: SourceText(body_text),
                bom,
                source_len,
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

/// Read-only zero-copy `SyntaxTreeServicePort` view over one flat preorder YAML AST slice.
pub(super) struct TsYamlTreeService<'ast, I> {
    /// Borrowed flat preorder AST nodes for this file.
    nodes: &'ast [FlatYamlNode],
    /// Precomputed block-scalar metadata sorted by `node_idx`.
    block_scalars: &'ast [BlockScalarInfo],
    /// Post-BOM `#` comment spans captured during parsing.
    comment_spans: &'ast [CommentSpan],
    /// Borrowed UTF-8 YAML source text (after optional BOM).
    source: SourceText<'ast>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Full source length in bytes (including BOM).
    source_len: Offset,
    /// Exclusive worker instrumentation kit.
    instruments: &'ast I,
    /// Lazily materialized lexical tokens and exact `KindMask`.
    lazy_tokens: OnceCell<LazyYamlTokens>,
    /// Borrowed worker-local mutable comments buffer consumed at most once on demand.
    comments_scratch: RefCell<CommentScratch<'ast>>,
    /// Lazily materialized `#` comments frozen from worker storage in byte order.
    comments: OnceCell<&'ast [RawComment]>,
    /// Lazily precomputed O(N) parent-linked RFC 6901 JSON Pointer table.
    pointers: OnceCell<Result<pointer::PointerTable, pointer::PointerInvariantError>>,
    /// Reusable per-file scratch buffer for decoding escaped or block YAML scalar facts.
    fact_scratch: RefCell<String>,
}

impl<'ast, I> From<TsYamlTreeInput<'ast, I>> for TsYamlTreeService<'ast, I> {
    fn from(input: TsYamlTreeInput<'ast, I>) -> Self {
        Self {
            nodes: input.nodes,
            block_scalars: input.block_scalars,
            comment_spans: input.comment_spans,
            source: input.source,
            bom: input.bom,
            source_len: input.source_len,
            instruments: input.instruments,
            lazy_tokens: OnceCell::new(),
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            pointers: OnceCell::new(),
            fact_scratch: RefCell::new(String::new()),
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
    pub(super) fn facts_of(&self, flat: FlatYamlNode) -> NodeFacts {
        NodeFacts {
            kind: schemas::flat_kind_bits(flat.kind),
            field: schemas::flat_field_code(flat.field),
            tag: OperatorTag::Absent,
            span: schemas::flat_node_span(flat, self.bom, self.source_len),
        }
    }

    /// Lazily materialize lexical tokens and their `KindMask` at most once per file.
    #[inline]
    fn ensure_tokens(&self) -> &LazyYamlTokens {
        self.lazy_tokens
            .get_or_init(|| tokens::scan_tokens(self.nodes, self.comment_spans, self.source))
    }

    /// Obtain or lazily build the O(N) parent-linked RFC 6901 JSON Pointer table once per file.
    #[inline]
    fn pointer_table(&self) -> Result<&pointer::PointerTable, WalkError> {
        let built = self.pointers.get_or_init(|| {
            self.instruments.measure(TsYamlPoint::Pointer.into(), || {
                pointer::PointerTable::build(self.nodes, self.block_scalars, self.source)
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
        match self.nodes.get(schemas::u32_to_usize(node.0)) {
            Some(&flat) => self.facts_of(flat),
            None => NodeFacts {
                kind: schemas::flat_kind_bits(FlatKind::Stream),
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset::from(0_u32),
                    end: Offset::from(0_u32),
                },
            },
        }
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        match self.nodes.get(schemas::u32_to_usize(node.0)) {
            Some(flat) => schemas::flat_kind_bits(flat.kind),
            None => schemas::flat_kind_bits(FlatKind::Stream),
        }
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        match self.nodes.get(schemas::u32_to_usize(node.0)) {
            Some(flat) => schemas::flat_is_leaf(flat.kind),
            None => Flag::Raised,
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        match self.nodes.get(schemas::u32_to_usize(node.0)) {
            Some(flat) => flat.edges,
            None => SiblingEdges::Neither,
        }
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let YamlNode { .. } = node;
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return;
        };
        let mut child = node.0.saturating_add(1_u32);
        while child < flat.subtree_end {
            out.push(YamlNode(child));
            let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            child = child_flat.subtree_end;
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
            FlatField::Key
        } else if field == FieldCode::from(Field::Value) {
            FlatField::Value
        } else {
            return FieldChild::Absent;
        };
        schemas::pair_field_child(self.nodes, node.0, target)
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
            | SyntaxProperty::ExpressionPure => Ok(facts::node_local_fact(
                self.nodes,
                self.block_scalars,
                node,
                self.source,
                property,
            )
            .unwrap_or(SyntaxValue::Absent)),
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
            return Ok(facts::with_static_name_bytes(
                self.nodes,
                self.block_scalars,
                node,
                self.source,
                &self.fact_scratch,
                inspect,
            ));
        }
        if property == SyntaxProperty::StringDecoded {
            return Ok(facts::with_string_decoded_bytes(
                self.nodes,
                self.block_scalars,
                node,
                self.source,
                &self.fact_scratch,
                inspect,
            ));
        }
        if property == SyntaxProperty::NumericDigits {
            return Ok(
                match facts::numeric_digits_str(self.nodes, node, self.source) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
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
        let owner_span = schemas::node_span(self.nodes, owner, self.bom, self.source_len);
        if token.span.start < owner_span.start || token.span.end > owner_span.end {
            return Ok(SyntaxValue::Absent);
        }
        if property == SyntaxProperty::StaticName {
            let shift = schemas::u32_to_usize(u32::from(self.bom));
            let start = schemas::u32_to_usize(u32::from(token.span.start)).saturating_sub(shift);
            let end = schemas::u32_to_usize(u32::from(token.span.end)).saturating_sub(shift);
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
        self.ensure_tokens().token_kinds[kind]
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
        tokens::span_tokens(&lazy.tokens, target, self.bom, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let lazy = self.ensure_tokens();
        tokens::file_tokens(&lazy.tokens, self.bom, selection, out);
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
                        tokens::collect_comments_into(
                            self.comment_spans,
                            self.source,
                            self.bom,
                            buf,
                        );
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
    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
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
