//! Pure-Rust iterative flat-preorder `SyntaxTreeServicePort` and `PreorderWalkServicePort` for YAML 1.2 backed by `ryo_parser_yaml`.

use super::constants::{FACT_SCRATCH_RETAIN_BYTES, PROVIDER_IDENTITY};
use super::passes::{expr_key, facts, pointer, token_bits, tokens};
use super::schemas;
use super::types::{
    CommentScratch, ExprKeyScratch, FactMiss, NodeFlagBits, PointerError, PointerLookup,
    PointerScratch, PointerTable, SourceText, TokenView, TsYamlPoint, TsYamlStorage,
    TsYamlTreeInput, YamlNode, YamlTextBuffer,
};
use crate::domain::fields::types::Field;
use crate::domain::syntax::types::YamlFileRecognition;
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
    KindMask, NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxFactOwnedBytes, SyntaxToken,
    SyntaxTokenList, TokenKindMasks, TokenSelection, WalkDecision,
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
use ryo_parser::tree::types::{FlatNode, ParserSource, SourceSpan};
use ryo_parser_yaml::{
    BlockScalarInfo, CommentSpan, Field as ParserField, NodeFlagEntry, NodeKind, TokenPresence,
};

/// Local tree-view selection wired by the adapter factory.
pub(super) trait TsYamlViewSelection<I> {
    /// Borrowed read-only syntax tree implementation for one parsed YAML file.
    type View<'v>: SyntaxTreeServicePort + From<TsYamlTreeInput<'v, I>>
    where
        I: 'v;
}

/// Internal session contract walking a parsed YAML arena through its read-only `SyntaxTreeServicePort`.
trait SyntaxTreeViewServicePort {
    /// Bind this session's parsed arena into its selected tree view and drive the bound consumer walk.
    fn walk_view(&mut self, source: SourceText<'_>) -> Result<(), WalkError>;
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
        self.instruments
            .measure(TsYamlPoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments
            .measure(TsYamlPoint::ProviderIdentity.into(), || {
                NameText::from(PROVIDER_IDENTITY)
            })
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

impl<'a, I, C>
    From<(
        &'a SyntaxTreeTsYamlAdapter<I>,
        TreeSessionContext<'a, C, TsYamlStorage>,
    )> for TsYamlSessionService<'a, I, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeTsYamlAdapter<I>,
            TreeSessionContext<'a, C, TsYamlStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

impl<I, C> SyntaxTreeViewServicePort for TsYamlSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
    Self: TsYamlViewSelection<I>,
{
    fn walk_view(&mut self, source: SourceText<'_>) -> Result<(), WalkError> {
        let parsed = self.storage.parser.view();
        let view = <Self as TsYamlViewSelection<I>>::View::from(TsYamlTreeInput {
            nodes: parsed.tree.nodes,
            node_flags: parsed.node_flags,
            node_flag_bits: NodeFlagBits(parsed.node_flag_bits),
            block_scalars: parsed.block_scalars,
            comment_spans: parsed.comment_spans,
            present_tokens: parsed.present_tokens,
            source,
            instruments: &self.adapter.instruments,
            comments: &mut self.storage.comments,
        });
        C::Walk::from((&mut *self.consumer, &view)).run()
    }
}

impl<I, C> SyntaxTreeSessionServicePort for TsYamlSessionService<'_, I, C>
where
    I: Instruments,
    C: TreeConsumerServicePort,
    Self: TsYamlViewSelection<I>,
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

        self.storage.parser.reset_storage();
        schemas::reset_storage(self.storage);
        let validator = self.consumer.flat_tree_validator();
        let parser_source = ParserSource::from(full_text);
        let parse_res = self
            .adapter
            .instruments
            .measure(TsYamlPoint::Parse.into(), || {
                let parsed = self.storage.parser.parse(parser_source)?;
                validator
                    .validate_flat_tree(parsed.tree, parser_source)
                    .map_err(ParseError::InvalidTree)?;
                let summary = parsed.extra;
                validator
                    .validate_monotonic_spans(
                        parser_source,
                        self.storage.parser.comment_spans().iter().map(|comment| {
                            SourceSpan {
                                start: comment.start,
                                end: comment.end,
                            }
                        }),
                    )
                    .map_err(ParseError::InvalidTree)?;
                Ok(summary)
            });
            let Err(err) = parse_res else {
                let walk_result = self.walk_view(SourceText(full_text));
                self.storage.parser.reset_storage();
                schemas::reset_storage(self.storage);
                walk_result?;
                return Ok(SyntaxAcceptance::Accepted);
            };
            let result = match err {
                ParseError::Syntax { start, end, .. } => {
                    self.storage.diagnostics.push(ByteSpan {
                        start: Offset::from(start),
                        end: Offset::from(end),
                    });
                    for span in &self.storage.diagnostics {
                        self.consumer.syntax_diagnostic(*span);
                    }
                    Err(WalkError::Rejected)
                }
                ParseError::SourceTooLarge { .. }
                | ParseError::NodeIndexOverflow { .. }
                | ParseError::UnbalancedBuilderFrame { .. }
                | ParseError::UnclosedBuilderFrames { .. }
                | ParseError::EmptyTree
                | ParseError::InvalidTree(_) => Err(WalkError::Library),
            };
            self.storage.parser.reset_storage();
            schemas::reset_storage(self.storage);
            result
    }
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one validated flat preorder YAML AST slice.
pub(super) struct TsYamlTreeService<'ast, I> {
    /// Borrowed validated flat preorder AST nodes for this file.
    nodes: &'ast [FlatNode<NodeKind, ParserField>],
    /// Sparse sorted per-node scalar/document auxiliary flags (`Plain` omitted).
    node_flags: &'ast [NodeFlagEntry],
    /// Dense 1-bit-per-node auxiliary flag bitset for O(1) scalar decode gating.
    node_flag_bits: NodeFlagBits<'ast>,
    /// Precomputed block-scalar metadata sorted by `node_index`.
    block_scalars: &'ast [BlockScalarInfo],
    /// Sorted `#` comment spans captured during scanning.
    comment_spans: &'ast [CommentSpan],
    /// Compact 4-byte bitset of YAML 1.2 lexical tokens observed during parsing.
    present_tokens: TokenPresence,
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
    pointers: OnceCell<Result<PointerTable, PointerError>>,
    /// Reusable per-file scratch buffer for decoding escaped, folded, or block YAML scalar facts.
    fact_scratch: RefCell<YamlTextBuffer>,
    /// Reusable per-file scratch buffers for iterative `ExpressionKey` canonicalization.
    expr_scratch: RefCell<ExprKeyScratch>,
    /// Reusable per-file scratch buffers for on-demand RFC 6901 pointer materialization.
    pointer_scratch: RefCell<PointerScratch>,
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
            token_kinds: token_bits::token_kind_mask(input.present_tokens),
            source: input.source,
            instruments: input.instruments,
            comments_scratch: RefCell::new(CommentScratch::Available(input.comments)),
            comments: OnceCell::new(),
            pointers: OnceCell::new(),
            fact_scratch: RefCell::new(YamlTextBuffer(String::new())),
            expr_scratch: RefCell::new(schemas::empty_expr_key_scratch()),
            pointer_scratch: RefCell::new(schemas::empty_pointer_scratch()),
        }
    }
}

impl<'ast, I: Instruments> TsYamlTreeService<'ast, I> {
    /// Build a zero-copy `TokenView` over this file's flat AST and metadata.
    #[inline]
    const fn token_view(&self) -> TokenView<'ast> {
        TokenView {
            nodes: self.nodes,
            node_flags: self.node_flags,
            comments: self.comment_spans,
            source: self.source,
            present: self.present_tokens,
        }
    }

    /// Obtain or lazily build the O(N) parent-linked RFC 6901 JSON Pointer table once per file.
    #[inline]
    fn pointer_table(&self) -> Result<&PointerTable, WalkError> {
        let built = self.pointers.get_or_init(|| {
            self.instruments.measure(TsYamlPoint::Pointer.into(), || {
                pointer::build_pointer_table(
                    self.nodes,
                    self.node_flag_bits,
                    self.block_scalars,
                    self.source,
                )
            })
        });
        match built {
            Ok(table) => Ok(table),
            Err(PointerError::Invariant) => Err(WalkError::Library),
        }
    }

    /// Take the reusable decoded-scalar scratch buffer without holding a `RefCell` borrow across callbacks.
    #[inline]
    fn take_fact_scratch(&self) -> YamlTextBuffer {
        let mut slot = self.fact_scratch.borrow_mut();
        let mut buf = core::mem::take(&mut slot.0);
        buf.clear();
        YamlTextBuffer(buf)
    }

    /// Restore the decoded-scalar scratch buffer with bounded retained capacity.
    #[inline]
    fn restore_fact_scratch(&self, mut scratch: YamlTextBuffer) {
        if scratch.0.capacity() > FACT_SCRATCH_RETAIN_BYTES {
            scratch.0.clear();
            scratch.0.shrink_to(FACT_SCRATCH_RETAIN_BYTES);
        }
        let mut slot = self.fact_scratch.borrow_mut();
        if scratch.0.capacity() >= slot.0.capacity() {
            *slot = scratch;
        }
    }

    /// Take the reusable expression-key scratch buffers without holding a `RefCell` borrow across callbacks.
    #[inline]
    fn take_expr_scratch(&self) -> ExprKeyScratch {
        let mut slot = self.expr_scratch.borrow_mut();
        core::mem::replace(&mut *slot, schemas::empty_expr_key_scratch())
    }

    /// Restore the expression-key scratch buffers with bounded retained capacity.
    #[inline]
    fn restore_expr_scratch(&self, mut scratch: ExprKeyScratch) {
        expr_key::clear_and_cap_scratch(&mut scratch);
        let mut slot = self.expr_scratch.borrow_mut();
        if scratch.canonical.out.0.capacity() >= slot.canonical.out.0.capacity() {
            *slot = scratch;
        }
    }

    /// Take the reusable pointer materialization scratch buffers without holding a `RefCell` borrow.
    #[inline]
    fn take_pointer_scratch(&self) -> PointerScratch {
        let mut slot = self.pointer_scratch.borrow_mut();
        core::mem::replace(&mut *slot, schemas::empty_pointer_scratch())
    }

    /// Restore the pointer materialization scratch buffers with bounded retained capacity.
    #[inline]
    fn restore_pointer_scratch(&self, mut scratch: PointerScratch) {
        pointer::cap_pointer_scratch(&mut scratch);
        let mut slot = self.pointer_scratch.borrow_mut();
        if scratch.output.0.capacity() >= slot.output.0.capacity() {
            *slot = scratch;
        }
    }
}

/// Bound linear-array preorder traversal session pairing `TsYamlTreeService` with one engine visitor.
pub(super) struct TsYamlPreorderWalkService<'a, T, V> {
    /// Borrowed YAML syntax-tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsYamlPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, V> PreorderWalkServicePort for TsYamlPreorderWalkService<'_, TsYamlTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<YamlNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let nodes = self.tree.nodes;
        let mut leaves = Vec::with_capacity(64_usize);
        let mut struct_depth = 0_usize;
        let mut idx = 0_usize;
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
                    let node = YamlNode(schemas::checked_u32(idx)?);
                    self.visitor
                        .visit_leaf(node, schemas::flat_node_facts(flat))?;
                    end
                }
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let node = YamlNode(schemas::checked_u32(idx)?);
                    let dec = if interest == NodeInterest::AncestorsOnly {
                        self.visitor.enter_ancestor(node, kind)?
                    } else {
                        self.visitor.enter(node, schemas::flat_node_facts(flat))?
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
        schemas::flat_node_facts(schemas::require_node(self.nodes, node))
    }

    #[inline]
    fn node_kind(&self, node: Self::Node) -> KindBits {
        schemas::flat_kind_bits(schemas::require_node(self.nodes, node).kind)
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        schemas::flat_is_leaf(schemas::require_node(self.nodes, node).kind)
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        schemas::sibling_position_to_edges(
            schemas::require_node(self.nodes, node).sibling_position,
        )
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let YamlNode(_) = node;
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
        let target = if field == FieldCode::from(Field::Key) {
            ParserField::Key
        } else if field == FieldCode::from(Field::Value) {
            ParserField::Value
        } else {
            return FieldChild::Absent;
        };
        schemas::pair_field_child(self.nodes, node, target)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        tokens::direct_tokens(self.token_view(), node, selection, &mut out.0);
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        if property == SyntaxProperty::ExpressionKey {
            let mut scratch = self.take_expr_scratch();
            let res = expr_key::expression_key(
                self.nodes,
                self.node_flag_bits,
                self.block_scalars,
                node,
                self.source,
                &mut scratch,
            );
            self.restore_expr_scratch(scratch);
            return match res {
                Ok(value) => Ok(value),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(SyntaxValue::Absent),
                Err(FactMiss::Invariant) => Err(WalkError::Library),
            };
        }
        if property == SyntaxProperty::QualifiedName {
            let table = self.pointer_table()?;
            let mut scratch = self.take_pointer_scratch();
            let outcome = match pointer::resolve_pointer(table, node, &mut scratch) {
                Ok(PointerLookup::Found(ptr)) => Ok(SyntaxValue::Text(ptr.0.into())),
                Ok(PointerLookup::Absent | PointerLookup::Unrepresentable) => {
                    Ok(SyntaxValue::Absent)
                }
                Err(PointerError::Invariant) => Err(WalkError::Library),
            };
            self.restore_pointer_scratch(scratch);
            return outcome;
        }
        match facts::node_local_fact(
            self.nodes,
            self.node_flag_bits,
            self.block_scalars,
            node,
            self.source,
            property,
        ) {
            Ok(value) => Ok(value),
            Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(SyntaxValue::Absent),
            Err(FactMiss::Invariant) => Err(WalkError::Library),
        }
    }

    #[inline]
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if property == SyntaxProperty::StaticName {
            let mut scratch = self.take_fact_scratch();
            let outcome = match facts::resolve_static_name_bytes(
                self.nodes,
                self.node_flag_bits,
                self.block_scalars,
                node,
                self.source,
                &mut scratch,
            ) {
                Ok(bytes) => Ok(match core::str::from_utf8(bytes.0) {
                    Ok(text) => SyntaxFactBytes::from(text),
                    Err(_) => SyntaxFactBytes::Owned(SyntaxFactOwnedBytes(bytes.0.into())),
                }),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(SyntaxFactBytes::Absent),
                Err(FactMiss::Invariant) => Err(WalkError::Library),
            };
            self.restore_fact_scratch(scratch);
            return outcome;
        }
        if property == SyntaxProperty::StringDecoded {
            let mut scratch = self.take_fact_scratch();
            let outcome = match facts::resolve_string_decoded_bytes(
                self.nodes,
                self.node_flag_bits,
                self.block_scalars,
                node,
                self.source,
                &mut scratch,
            ) {
                Ok(bytes) => Ok(match core::str::from_utf8(bytes.0) {
                    Ok(text) => SyntaxFactBytes::from(text),
                    Err(_) => SyntaxFactBytes::Owned(SyntaxFactOwnedBytes(bytes.0.into())),
                }),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(SyntaxFactBytes::Absent),
                Err(FactMiss::Invariant) => Err(WalkError::Library),
            };
            self.restore_fact_scratch(scratch);
            return outcome;
        }
        if property == SyntaxProperty::NumericDigits {
            return match facts::numeric_digits_slice(self.nodes, node, self.source) {
                Ok(text) => Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                    text.0.as_bytes(),
                ))),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(SyntaxFactBytes::Absent),
                Err(FactMiss::Invariant) => Err(WalkError::Library),
            };
        }
        if property == SyntaxProperty::ExpressionKey {
            let mut scratch = self.take_expr_scratch();
            let outcome = match expr_key::write_expression_key(
                self.nodes,
                self.node_flag_bits,
                self.block_scalars,
                node,
                self.source,
                &mut scratch,
            ) {
                Ok(text) => Ok(SyntaxFactBytes::from(text.0)),
                Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(SyntaxFactBytes::Absent),
                Err(FactMiss::Invariant) => Err(WalkError::Library),
            };
            self.restore_expr_scratch(scratch);
            return outcome;
        }
        if property == SyntaxProperty::QualifiedName {
            let table = self.pointer_table()?;
            let mut scratch = self.take_pointer_scratch();
            let outcome = match pointer::resolve_pointer(table, node, &mut scratch) {
                Ok(PointerLookup::Found(ptr)) => Ok(SyntaxFactBytes::from(ptr.0)),
                Ok(PointerLookup::Absent | PointerLookup::Unrepresentable) => {
                    Ok(SyntaxFactBytes::Absent)
                }
                Err(PointerError::Invariant) => Err(WalkError::Library),
            };
            self.restore_pointer_scratch(scratch);
            return outcome;
        }
        if let SyntaxValue::Text(text) = self.fact(node, property)? {
            Ok(SyntaxFactBytes::Text(text))
        } else {
            Ok(SyntaxFactBytes::Absent)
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

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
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
        out: &mut SyntaxTokenList,
    ) {
        let target = if span.start < span.end {
            span
        } else {
            schemas::node_span(self.nodes, node)
        };
        tokens::span_tokens(self.token_view(), node, target, selection, &mut out.0);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        tokens::file_tokens(self.token_view(), selection, &mut out.0);
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
    }

    fn comments(&self) -> &[RawComment] {
        self.comments.get_or_init(|| {
            let mut slot = self.comments_scratch.borrow_mut();
            match core::mem::replace(&mut *slot, CommentScratch::Taken) {
                CommentScratch::Available(buf) => {
                    self.instruments.measure(TsYamlPoint::Comments.into(), || {
                        token_bits::collect_comments_into(self.comment_spans, self.source, buf);
                    });
                    schemas::freeze_comments(buf)
                }
                CommentScratch::Taken => &[],
            }
        })
    }

    #[inline]
    fn logical_line_end(&self, offset: Offset) -> Offset { offset }
    #[inline]
    fn scoped_directives(&self, out: &mut ScopedDirectiveList) { out.0.clear(); }
    #[inline]
    fn semantic_summary(&self) -> FileSemanticSummary { FileSemanticSummary::Unsupported }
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
        let YamlNode(_) = entry;
        Err(WalkError::Unsupported)
    }
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let YamlNode(_) = node;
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
        let YamlNode(_) = node;
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => Flag::Lowered,
        }
    }
}
