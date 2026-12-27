//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `jsonc_parser`.

use super::constants::{BOM, WALK_STACK_INIT_CAP};
use super::passes::pointer::RootValue;
use super::passes::{facts, pointer, tokens};
use super::schemas;
use super::types::{
    JsonInner, JsonNode, JsonPoint, JsonTreeInput, JsonTreeStorage, LazyJsonTokens, SourceText,
};
use crate::domain::fields::types::Field;
use crate::domain::syntax::types::{self as syntax_types, JsonDialect, Kind};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use jsonc_parser::ParseResult;
use jsonc_parser::ast::Value;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FactBytesMatch, FieldChild, NodeFacts, NodeInterest,
    NodeLookup, NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenKindMasks,
    TokenSelection, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree::service::{
    collect_file_tokens, collect_span_tokens,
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

/// Local read-only syntax-tree view factory bound to one JSON session.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed JSON file.
    type View<'ast>: SyntaxTreeServicePort
    where
        'a: 'ast;

    /// Construct a borrowed read-only syntax-tree view over `parsed`.
    fn view<'ast>(
        &self,
        parsed: &'ast ParseResult<'ast>,
        source: SourceText<'ast>,
        bom: Offset,
        source_len: Offset,
    ) -> Self::View<'ast>
    where
        'a: 'ast;
}

/// Zero-shadow-tree JSON/JSONC syntax-tree outbound adapter.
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

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(JsonPoint::Storage.into(), || JsonTreeStorage {
                errors: Vec::new(),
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
    /// Reusable worker-local scratch storage.
    storage: &'a mut JsonTreeStorage,
}

impl<'a, I, C> SyntaxTreeViewServicePort<'a> for JsonTreeSessionService<'a, I, C>
where
    I: Instruments,
{
    type View<'ast>
        = JsonTreeReader<'ast, I>
    where
        'a: 'ast;

    #[inline]
    fn view<'ast>(
        &self,
        parsed: &'ast ParseResult<'ast>,
        source: SourceText<'ast>,
        bom: Offset,
        source_len: Offset,
    ) -> Self::View<'ast>
    where
        'a: 'ast,
    {
        Self::View::from(JsonTreeInput {
            parsed,
            source,
            bom,
            source_len,
            instruments: &self.adapter.instruments,
        })
    }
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
        let source_len = u32::try_from(bytes.len()).map_or(Offset::from(u32::MAX), Offset::from);
        let Ok(full_text) = str::from_utf8(bytes) else {
            return Err(WalkError::Rejected);
        };
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let bom_len =
            u32::try_from(full_text.len().saturating_sub(body_text.len())).unwrap_or(u32::MAX);
        let bom = Offset::from(bom_len);

        let collect = schemas::collect_options();
        let options = schemas::parse_options(dialect);
        let parsed = self
            .adapter
            .instruments
            .measure(JsonPoint::Parse.into(), || {
                jsonc_parser::parse_to_ast(body_text, &collect, &options)
            });
        let ast = match parsed {
            Ok(ast) => ast,
            Err(err) => {
                self.consumer
                    .syntax_diagnostic(schemas::range_span(err.range(), bom));
                return Err(WalkError::Rejected);
            }
        };
        if dialect == JsonDialect::Strict && ast.value.is_none() {
            self.consumer.syntax_diagnostic(ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(0_u32),
            });
            return Err(WalkError::Rejected);
        }
        self.storage.errors.clear();
        self.storage.errors.shrink_to(64_usize);
        if let Some(root_val) = ast.value.as_ref() {
            schemas::collect_control_char_errors(
                root_val,
                SourceText(body_text),
                bom,
                &mut self.storage.errors,
            );
        }
        if !self.storage.errors.is_empty() {
            for &span in &self.storage.errors {
                self.consumer.syntax_diagnostic(span);
            }
            self.storage.errors.clear();
            self.storage.errors.shrink_to(64_usize);
            return Err(WalkError::Rejected);
        }

        let view = self.view(&ast, SourceText(body_text), bom, source_len);
        C::Walk::from((&mut *self.consumer, &view)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one live `jsonc_parser::ParseResult`.
pub(super) struct JsonTreeReader<'ast, I> {
    /// Borrowed `jsonc_parser` AST for this file.
    parsed: &'ast ParseResult<'ast>,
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
}

impl<'ast, I> From<JsonTreeInput<'ast, I>> for JsonTreeReader<'ast, I> {
    fn from(input: JsonTreeInput<'ast, I>) -> Self {
        Self {
            parsed: input.parsed,
            source: input.source,
            bom: input.bom,
            source_len: input.source_len,
            instruments: input.instruments,
            lazy_tokens: OnceCell::new(),
            comments: OnceCell::new(),
        }
    }
}

impl<I> JsonTreeReader<'_, I> {
    /// Lazily scan lexical tokens and their `KindMask` at most once per file.
    #[inline]
    fn ensure_tokens(&self) -> &LazyJsonTokens {
        self.lazy_tokens
            .get_or_init(|| tokens::scan_tokens(self.source))
    }
}

/// Preorder traversal frame for `JsonPreorderWalkService`.
enum JsonWalkFrame<'ast> {
    /// Enter or visit `JsonNode`.
    Enter(JsonNode<'ast>),
    /// Leave `JsonNode` after all descendants finish.
    Leave(JsonNode<'ast>),
}

/// Bound preorder traversal session pairing `JsonTreeReader` with one engine visitor.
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

impl<'ast, I, V> PreorderWalkServicePort for JsonPreorderWalkService<'_, JsonTreeReader<'ast, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<JsonNode<'ast>>,
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        let mut kids = Vec::with_capacity(16_usize);
        stack.push(JsonWalkFrame::Enter(self.tree.root()));
        while let Some(frame) = stack.pop() {
            match frame {
                JsonWalkFrame::Leave(node) => self.visitor.leave(node),
                JsonWalkFrame::Enter(node) => {
                    let kind = syntax_types::kind_bits(Kind::Node(schemas::node_kind(node)));
                    let leaf = schemas::is_leaf(node);
                    let descend = match self.visitor.interest(kind) {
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
                        NodeInterest::AncestorsOnly => {
                            if self.visitor.enter_ancestor(node, kind)? == WalkDecision::Descend {
                                stack.push(JsonWalkFrame::Leave(node));
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                        NodeInterest::Visit => {
                            let node_facts = self.tree.node(node);
                            if self.visitor.enter(node, node_facts)? == WalkDecision::Descend {
                                stack.push(JsonWalkFrame::Leave(node));
                                Flag::Raised
                            } else {
                                Flag::Lowered
                            }
                        }
                    };
                    if descend == Flag::Raised {
                        kids.clear();
                        self.tree.children(node, &mut kids);
                        stack.extend(kids.iter().rev().copied().map(JsonWalkFrame::Enter));
                    }
                }
            }
        }
        Ok(())
    }
}

impl<'ast, I: Instruments> SyntaxTreeServicePort for JsonTreeReader<'ast, I> {
    type Node = JsonNode<'ast>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = JsonPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        JsonNode {
            inner: JsonInner::Root,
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
        let JsonNode { .. } = node;
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        match node.inner {
            JsonInner::Root => {
                if let Some(root_val) = self.parsed.value.as_ref() {
                    out.push(JsonNode {
                        inner: JsonInner::Value(root_val),
                        field: FieldCode::from(Field::Value),
                        edges: SiblingEdges::Neither,
                    });
                }
            }
            JsonInner::Value(Value::Object(obj)) => {
                let total = obj.properties.len();
                out.reserve(total);
                for (index, prop) in obj.properties.iter().enumerate() {
                    out.push(JsonNode {
                        inner: JsonInner::Member(prop),
                        field: FieldCode::NO_FIELD,
                        edges: schemas::sibling_edges_at(index, total),
                    });
                }
            }
            JsonInner::Member(prop) => {
                out.push(JsonNode {
                    inner: JsonInner::PropName(&prop.name),
                    field: FieldCode::from(Field::Name),
                    edges: SiblingEdges::NoPrev,
                });
                out.push(JsonNode {
                    inner: JsonInner::Value(&prop.value),
                    field: FieldCode::from(Field::Value),
                    edges: SiblingEdges::NoNext,
                });
            }
            JsonInner::Value(Value::Array(arr)) => {
                let total = arr.elements.len();
                out.reserve(total);
                for (index, elem) in arr.elements.iter().enumerate() {
                    out.push(JsonNode {
                        inner: JsonInner::Value(elem),
                        field: FieldCode::NO_FIELD,
                        edges: schemas::sibling_edges_at(index, total),
                    });
                }
            }
            JsonInner::PropName(_)
            | JsonInner::Value(
                Value::StringLit(_)
                | Value::NumberLit(_)
                | Value::BooleanLit(_)
                | Value::NullKeyword(_),
            ) => {}
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if let FieldChild::Single(child) = self.field_child(node, field) {
            out.push(child);
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let name_code = FieldCode::from(Field::Name);
        let value_code = FieldCode::from(Field::Value);
        match node.inner {
            JsonInner::Root if field == value_code => {
                self.parsed
                    .value
                    .as_ref()
                    .map_or(FieldChild::Absent, |val| {
                        FieldChild::Single(JsonNode {
                            inner: JsonInner::Value(val),
                            field: value_code,
                            edges: SiblingEdges::Neither,
                        })
                    })
            }
            JsonInner::Member(prop) if field == name_code => FieldChild::Single(JsonNode {
                inner: JsonInner::PropName(&prop.name),
                field: name_code,
                edges: SiblingEdges::NoPrev,
            }),
            JsonInner::Member(prop) if field == value_code => FieldChild::Single(JsonNode {
                inner: JsonInner::Value(&prop.value),
                field: value_code,
                edges: SiblingEdges::NoNext,
            }),
            JsonInner::Root
            | JsonInner::Member(_)
            | JsonInner::PropName(_)
            | JsonInner::Value(_) => FieldChild::Absent,
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let lazy = self.ensure_tokens();
        tokens::direct_tokens(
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
                Ok(facts::node_local_fact(node, self.source, property)
                    .unwrap_or(SyntaxValue::Absent))
            }
            SyntaxProperty::QualifiedName => {
                let root_val = self
                    .parsed
                    .value
                    .as_ref()
                    .map_or(RootValue::Empty, RootValue::Present);
                let span = schemas::node_span(node, self.bom, self.source_len);
                let kind = schemas::node_kind(node);
                match pointer::resolve_pointer(root_val, span, kind, self.bom, self.source_len) {
                    pointer::PointerLookup::Found(ptr) => Ok(SyntaxValue::Text(ptr.into())),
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
                Err(_) => FactBytesMatch::Absent,
            });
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
    }

    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.ensure_tokens().token_kinds[kind]
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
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
    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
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
