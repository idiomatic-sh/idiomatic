//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `tree-sitter-yaml`.

use super::constants::{BOM, PARSER_RETAIN_BYTES};
use super::passes::{facts, pointer, tokens, walk::TsYamlPreorderWalkService};
use super::schemas;
use super::types::{
    FactMiss, MappedNode, MappedTsField, ParserSlot, SourceText, TsYamlPoint, TsYamlStorage,
    TsYamlTreeInput, YamlGrammarTables, YamlNode,
};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind, YamlFileRecognition};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell, RefMut};
use ryo_language::author::types::ByteSlice;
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
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty,
};
use std::sync::Arc;
use tree_sitter::{Node as TsNode, Parser, TreeCursor};

/// Local read-only syntax-tree view factory bound to one YAML session.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed YAML file.
    type View<'tree>: SyntaxTreeServicePort
    where
        'a: 'tree;

    /// Construct a borrowed read-only syntax-tree view over `root`.
    fn view<'tree>(
        &self,
        root: TsNode<'tree>,
        source: SourceText<'tree>,
        bom: Offset,
        source_len: Offset,
    ) -> Self::View<'tree>
    where
        'a: 'tree;
}

/// Zero-shadow-tree YAML syntax-tree outbound adapter.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeTsYamlAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
    /// Shared O(1) grammar lookup tables built once at adapter construction.
    tables: Arc<YamlGrammarTables>,
}

impl<I: Instruments> SyntaxTreeTsYamlAdapter<I> {
    /// Bind worker instruments and shared lookup tables once at adapter construction.
    pub(super) const fn new(instruments: I, tables: Arc<YamlGrammarTables>) -> Self {
        Self {
            instruments,
            tables,
        }
    }
}

impl<I: Instruments> SyntaxTreeOutboundPort for SyntaxTreeTsYamlAdapter<I> {
    type Storage = TsYamlStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(TsYamlPoint::Storage.into(), || TsYamlStorage {
                parser: ParserSlot::Uninitialized,
            })
    }

    fn capabilities(&self) -> ProviderCapabilities {
        let supported_properties = SyntaxPropertyMask::ALL
            .without(SyntaxProperty::NumericSuffix)
            .without(SyntaxProperty::NumericExact)
            .without(SyntaxProperty::RangeStart)
            .without(SyntaxProperty::RangeEnd)
            .without(SyntaxProperty::DecorationTarget)
            .without(SyntaxProperty::DecorationArguments)
            .without(SyntaxProperty::DecorationItem)
            .without(SyntaxProperty::BindingId)
            .without(SyntaxProperty::BindingKind)
            .without(SyntaxProperty::BindingState)
            .without(SyntaxProperty::BindingAccess)
            .without(SyntaxProperty::BindingReads)
            .without(SyntaxProperty::BindingWrites)
            .without(SyntaxProperty::BindingDepth)
            .without(SyntaxProperty::BindingValueReads)
            .without(SyntaxProperty::BindingDeclaration)
            .without(SyntaxProperty::BindingTarget)
            .without(SyntaxProperty::ScopeId)
            .without(SyntaxProperty::FlowReachable)
            .without(SyntaxProperty::FlowImplicitReturn)
            .without(SyntaxProperty::FlowPath)
            .without(SyntaxProperty::PatternStatus)
            .without(SyntaxProperty::PatternFlags)
            .without(SyntaxProperty::PatternCharacter)
            .without(SyntaxProperty::PatternClass)
            .without(SyntaxProperty::PatternSequence)
            .without(SyntaxProperty::PatternIssue)
            .without(SyntaxProperty::PatternReference);
        ProviderCapabilities {
            supported_properties,
            token_properties: [SyntaxProperty::StaticName].into_iter().collect(),
            static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
            string_decoded_source: StringDecodedSource::LocalSpan,
            multi_valued_fields: MultiValuedFields::EMPTY,
        }
    }

    fn provider_identity(&self) -> String {
        String::from("yaml:ts_yaml")
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = TsYamlSessionService<'a, I, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable `tree_sitter::Parser`.
pub(super) struct TsYamlSessionService<'a, I, C> {
    /// Owning adapter carrying instruments and lookup tables.
    adapter: &'a SyntaxTreeTsYamlAdapter<I>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local parser storage.
    storage: &'a mut TsYamlStorage,
}

impl<'a, I, C> SyntaxTreeViewServicePort<'a> for TsYamlSessionService<'a, I, C>
where
    I: Instruments,
{
    type View<'tree>
        = TsYamlTreeService<'tree, I>
    where
        'a: 'tree;

    #[inline]
    fn view<'tree>(
        &self,
        root: TsNode<'tree>,
        source: SourceText<'tree>,
        bom: Offset,
        source_len: Offset,
    ) -> Self::View<'tree>
    where
        'a: 'tree,
    {
        Self::View::from(TsYamlTreeInput {
            root,
            source,
            bom,
            source_len,
            tables: &self.adapter.tables,
            instruments: &self.adapter.instruments,
        })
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

/// Obtain or initialize the reusable `tree-sitter-yaml` parser inside worker storage.
fn ensure_parser(storage: &mut TsYamlStorage) -> Result<&mut Parser, WalkError> {
    if matches!(storage.parser, ParserSlot::Uninitialized) {
        let mut parser = Parser::new();
        if let Err(err) = parser.set_language(&schemas::yaml_language()) {
            debug_assert!(
                !err.to_string().is_empty(),
                "language error must carry details"
            );
            return Err(WalkError::Library);
        }
        storage.parser = ParserSlot::Ready(parser);
    }
    match &mut storage.parser {
        ParserSlot::Ready(parser) => Ok(parser),
        ParserSlot::Uninitialized => Err(WalkError::Library),
    }
}

/// Reset parser state between files, releasing large C parser buffers after oversized files.
fn reset_storage(storage: &mut TsYamlStorage, source_bytes: usize) {
    if source_bytes > PARSER_RETAIN_BYTES {
        storage.parser = ParserSlot::Uninitialized;
        return;
    }
    if let ParserSlot::Ready(parser) = &mut storage.parser {
        parser.reset();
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

        let parsed = {
            let parser = ensure_parser(self.storage)?;
            self.adapter
                .instruments
                .measure(TsYamlPoint::Parse.into(), || parser.parse(body_text, None))
        };
        let Some(tree) = parsed else {
            reset_storage(self.storage, body_text.len());
            return Err(WalkError::Library);
        };
        let root = tree.root_node();
        if root.has_error() {
            let mut spans = Vec::new();
            let err_result = schemas::collect_parse_errors(root, bom, &mut spans);
            if let Err(err) = err_result {
                drop(tree);
                reset_storage(self.storage, body_text.len());
                return Err(err);
            }
            for span in spans {
                self.consumer.syntax_diagnostic(span);
            }
            drop(tree);
            reset_storage(self.storage, body_text.len());
            return Err(WalkError::Rejected);
        }

        let view = self.view(root, SourceText(body_text), bom, source_len);
        let walk_result = C::Walk::from((&mut *self.consumer, &view)).run();
        drop(view);
        drop(tree);
        reset_storage(self.storage, body_text.len());
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one live `tree_sitter::Tree`.
pub(super) struct TsYamlTreeService<'tree, I> {
    /// Root `stream` node handle.
    root: TsNode<'tree>,
    /// Borrowed UTF-8 YAML source text (after optional BOM).
    source: SourceText<'tree>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Full source length in bytes (including BOM).
    source_len: Offset,
    /// Shared O(1) `tree-sitter-yaml` lookup tables.
    tables: &'tree Arc<YamlGrammarTables>,
    /// Exclusive worker instrumentation kit.
    instruments: &'tree I,
    /// Lazily initialized reusable per-file `TreeCursor` avoiding per-call C-heap allocations.
    cursor: OnceCell<RefCell<TreeCursor<'tree>>>,
    /// Lazily computed exact bitset of lexical token kinds.
    token_kinds: OnceCell<KindMask>,
    /// Lazily materialized `#` comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily precomputed O(N) parent-linked RFC 6901 JSON Pointer table.
    pointers: OnceCell<Result<pointer::PointerTable, pointer::PointerInvariantError>>,
    /// Reusable per-file scratch buffer for decoding escaped or block YAML scalar facts.
    fact_scratch: RefCell<String>,
}

impl<'tree, I> From<TsYamlTreeInput<'tree, I>> for TsYamlTreeService<'tree, I> {
    fn from(input: TsYamlTreeInput<'tree, I>) -> Self {
        Self {
            root: input.root,
            source: input.source,
            bom: input.bom,
            source_len: input.source_len,
            tables: input.tables,
            instruments: input.instruments,
            cursor: OnceCell::new(),
            token_kinds: OnceCell::new(),
            comments: OnceCell::new(),
            pointers: OnceCell::new(),
            fact_scratch: RefCell::new(String::new()),
        }
    }
}

impl<'tree, I: Instruments> TsYamlTreeService<'tree, I> {
    /// Borrow the shared `tree-sitter-yaml` grammar lookup tables.
    #[inline]
    pub(super) fn tables(&self) -> &'tree YamlGrammarTables {
        self.tables
    }

    /// Leading BOM byte shift for this YAML file.
    #[inline]
    pub(super) const fn bom(&self) -> Offset {
        self.bom
    }

    /// Borrow the lazily initialized reusable per-file `TreeCursor`.
    #[inline]
    fn borrow_cursor(&self) -> RefMut<'_, TreeCursor<'tree>> {
        self.cursor
            .get_or_init(|| RefCell::new(self.root.walk()))
            .borrow_mut()
    }

    /// Obtain or lazily build the O(N) parent-linked RFC 6901 JSON Pointer table once per file.
    #[inline]
    fn pointer_table(&self) -> Result<&pointer::PointerTable, WalkError> {
        let built = self.pointers.get_or_init(|| {
            self.instruments.measure(TsYamlPoint::Pointer.into(), || {
                pointer::PointerTable::build(self.root, self.source, self.tables)
            })
        });
        match built {
            Ok(table) => Ok(table),
            Err(pointer::PointerInvariantError) => Err(WalkError::Library),
        }
    }

    /// Map a `tree_sitter::Node` to its Ryo `KindBits` in O(1).
    #[inline]
    pub(super) fn kind_bits_of(&self, node: TsNode<'tree>) -> KindBits {
        match self.tables.node_by_id.get(usize::from(node.kind_id())) {
            Some(&MappedNode::Known(kind)) => syntax_types::kind_bits(Kind::Node(kind)),
            Some(&MappedNode::NotNode) | None => syntax_types::kind_bits(Kind::Extra(Extra::Error)),
        }
    }

    /// Build `NodeFacts` for `yaml_node`.
    #[inline]
    pub(super) fn facts_of(&self, yaml_node: YamlNode<'tree>) -> NodeFacts {
        NodeFacts {
            kind: self.kind_bits_of(yaml_node.inner),
            field: yaml_node.field,
            tag: OperatorTag::Absent,
            span: schemas::node_span(yaml_node.inner, self.root, self.bom, self.source_len),
        }
    }
}

impl<'tree, I: Instruments> SyntaxTreeServicePort for TsYamlTreeService<'tree, I> {
    type Node = YamlNode<'tree>;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TsYamlPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        YamlNode {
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
        let YamlNode { .. } = node;
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let start = out.len();
        let mut cursor = self.borrow_cursor();
        cursor.reset(node.inner);
        if !cursor.goto_first_child() {
            return;
        }
        loop {
            let child = cursor.node();
            if matches!(schemas::kind_of(child, self.tables), MappedNode::Known(_)) {
                let field = schemas::cursor_field_code(&cursor, self.tables);
                out.push(YamlNode {
                    inner: child,
                    field,
                    edges: SiblingEdges::Both,
                });
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
        if let Some(slice) = out.get_mut(start..) {
            match slice {
                [] => {}
                [sole] => sole.edges = SiblingEdges::Neither,
                [first, .., last] => {
                    first.edges = SiblingEdges::NoPrev;
                    last.edges = SiblingEdges::NoNext;
                }
            }
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        if let FieldChild::Single(child) = self.field_child(node, field) {
            out.push(child);
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let Some(&MappedTsField::Present(ts_field_id)) =
            self.tables.ts_field_by_code.get(usize::from(field.0))
        else {
            return FieldChild::Absent;
        };
        let Some(child) = node.inner.child_by_field_id(ts_field_id.get()) else {
            return FieldChild::Absent;
        };
        if matches!(schemas::kind_of(child, self.tables), MappedNode::Known(_)) {
            FieldChild::Single(YamlNode {
                inner: child,
                field,
                edges: SiblingEdges::Both,
            })
        } else {
            FieldChild::Absent
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        let mut cursor = self.borrow_cursor();
        tokens::direct_tokens(
            node.inner,
            self.bom,
            self.tables,
            selection,
            &mut cursor,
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
                    facts::node_local_fact(node.inner, self.source, self.tables, property)
                        .unwrap_or(SyntaxValue::Absent),
                )
            }
            SyntaxProperty::QualifiedName => {
                let table = self.pointer_table()?;
                let Ok(lookup) =
                    table.with_pointer(node.inner, |ptr| SyntaxValue::Text(ptr.into()))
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
                node.inner,
                self.source,
                self.tables,
                &self.fact_scratch,
                inspect,
            ));
        }
        if property == SyntaxProperty::StringDecoded {
            return Ok(facts::with_string_decoded_bytes(
                node.inner,
                self.source,
                self.tables,
                &self.fact_scratch,
                inspect,
            ));
        }
        if property == SyntaxProperty::NumericDigits {
            return Ok(
                match facts::numeric_digits_str(node.inner, self.source, self.tables) {
                    Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
                    Err(FactMiss::Inapplicable | FactMiss::Overflow) => FactBytesMatch::Absent,
                },
            );
        }
        if property == SyntaxProperty::QualifiedName {
            let table = self.pointer_table()?;
            let Ok(lookup) = table.with_pointer(node.inner, |ptr| inspect(ptr.as_bytes())) else {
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
        let owner_span = schemas::node_span(owner.inner, self.root, self.bom, self.source_len);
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
        let mask = self
            .token_kinds
            .get_or_init(|| tokens::collect_token_kinds(self.root, self.source, self.tables));
        mask[kind]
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
            self.instruments.measure(TsYamlPoint::Comments.into(), || {
                tokens::collect_comments(self.root, self.source, self.bom, self.tables)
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
