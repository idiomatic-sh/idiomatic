//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over `tree-sitter-yaml`.

use super::constants::{BOM, WALK_STACK_INIT_CAP};
use super::passes::{facts, pointer, tokens};
use super::schemas;
use super::types::{
    CursorStep, FrameLeave, MappedNode, MappedTsField, ParserSlot, PointerKey, PointerTable,
    SingleMatch, SourceText, TsYamlPoint, TsYamlStorage, TsYamlTreeInput, WalkStep,
    YamlGrammarTables, YamlNode,
};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind, YamlFileRecognition};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use core::num::NonZeroUsize;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, FieldChild, FlowDemand, KindMask, NodeFacts, NodeInterest, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
    WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, Instruments, KindBits, NameText, Offset, SyntaxAcceptance,
    SyntaxProperty, TokenDemand,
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
        demand: TokenDemand,
        token_kinds: KindMask,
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
            .measure(TsYamlPoint::Storage.into(), TsYamlStorage::default)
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
        demand: TokenDemand,
        token_kinds: KindMask,
    ) -> Self::View<'tree>
    where
        'a: 'tree,
    {
        Self::View::from(TsYamlTreeInput {
            root,
            source,
            bom,
            source_len,
            demand,
            tables: &self.adapter.tables,
            instruments: &self.adapter.instruments,
            token_kinds,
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
            debug_assert!(!err.to_string().is_empty(), "language error must carry details");
            return Err(WalkError::Library);
        }
        storage.parser = ParserSlot::Ready(parser);
    }
    match &mut storage.parser {
        ParserSlot::Ready(parser) => Ok(parser),
        ParserSlot::Uninitialized => Err(WalkError::Library),
    }
}

/// Reset parser state between files so worker storage stays bounded.
fn reset_storage(storage: &mut TsYamlStorage) {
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
        demand: TokenDemand,
        flow: FlowDemand,
    ) -> Result<SyntaxAcceptance, WalkError> {
        match flow {
            FlowDemand::Dormant | FlowDemand::Active => {}
        }
        if YamlFileRecognition::from(file) == YamlFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let bytes = <&[u8]>::from(source);
        let source_len = u32::try_from(bytes.len()).map_or(Offset::from(u32::MAX), Offset::from);
        let Ok(full_text) = str::from_utf8(bytes) else {
            return Err(WalkError::Rejected);
        };
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let bom_len = u32::try_from(full_text.len().saturating_sub(body_text.len()))
            .unwrap_or(u32::MAX);
        let bom = Offset::from(bom_len);

        let parsed = {
            let parser = ensure_parser(self.storage)?;
            self.adapter
                .instruments
                .measure(TsYamlPoint::Parse.into(), || parser.parse(body_text, None))
        };
        let Some(tree) = parsed else {
            reset_storage(self.storage);
            return Err(WalkError::Library);
        };
        let root = tree.root_node();
        if root.has_error() {
            let mut spans = Vec::new();
            schemas::collect_parse_errors(root, bom, &mut spans);
            for span in spans {
                self.consumer.syntax_diagnostic(span);
            }
            drop(tree);
            reset_storage(self.storage);
            return Err(WalkError::Rejected);
        }

        let token_kinds = if demand == TokenDemand::WithTokens {
            tokens::collect_token_kinds(root, SourceText(body_text), &self.adapter.tables)
        } else {
            KindMask::default()
        };
        let view = self.view(
            root,
            SourceText(body_text),
            bom,
            source_len,
            demand,
            token_kinds,
        );
        let walk_result = C::Walk::from((&mut *self.consumer, &view)).run();
        drop(view);
        drop(tree);
        reset_storage(self.storage);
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
    /// Caller's lexical token demand.
    demand: TokenDemand,
    /// Shared O(1) `tree-sitter-yaml` lookup tables.
    tables: &'tree Arc<YamlGrammarTables>,
    /// Exclusive worker instrumentation kit.
    instruments: &'tree I,
    /// Exact bitset of lexical token kinds when `demand == WithTokens`.
    token_kinds: KindMask,
    /// Lazily materialized `#` comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
    /// Lazily materialized RFC 6901 JSON Pointer table.
    pointers: OnceCell<PointerTable>,
}

impl<'tree, I> From<TsYamlTreeInput<'tree, I>> for TsYamlTreeService<'tree, I> {
    fn from(input: TsYamlTreeInput<'tree, I>) -> Self {
        Self {
            root: input.root,
            source: input.source,
            bom: input.bom,
            source_len: input.source_len,
            demand: input.demand,
            tables: input.tables,
            instruments: input.instruments,
            token_kinds: input.token_kinds,
            comments: OnceCell::new(),
            pointers: OnceCell::new(),
        }
    }
}

impl<'tree, I: Instruments> TsYamlTreeService<'tree, I> {
    /// Map a `tree_sitter::Node` to its Ryo `KindBits` in O(1).
    #[inline]
    fn kind_bits_of(&self, node: TsNode<'tree>) -> KindBits {
        match self.tables.node_by_id.get(usize::from(node.kind_id())) {
            Some(&MappedNode::Known(kind)) => syntax_types::kind_bits(Kind::Node(kind)),
            Some(&MappedNode::NotNode) | None => syntax_types::kind_bits(Kind::Extra(Extra::Error)),
        }
    }

    /// Build `NodeFacts` for `yaml_node`.
    #[inline]
    fn facts_of(&self, yaml_node: YamlNode<'tree>) -> NodeFacts {
        NodeFacts {
            kind: self.kind_bits_of(yaml_node.inner),
            field: yaml_node.field,
            tag: OperatorTag::Absent,
            span: schemas::node_span(yaml_node.inner, self.bom, self.source_len),
        }
    }
}

/// Bound zero-allocation preorder traversal session over `TsYamlTreeService` using `TreeCursor`.
pub(crate) struct TsYamlPreorderWalkService<'a, T, V> {
    /// Borrowed `tree-sitter-yaml` syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for TsYamlPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

/// Advance `cursor` one raw step without touching visitor or stack state.
fn advance_cursor(cursor: &mut TreeCursor<'_>, step: &mut WalkStep) -> CursorStep {
    match *step {
        WalkStep::Descend => {
            if cursor.goto_first_child() {
                CursorStep::AtNode
            } else {
                *step = WalkStep::Advance;
                CursorStep::LeaveParent
            }
        }
        WalkStep::Advance => {
            if cursor.goto_next_sibling() {
                CursorStep::AtNode
            } else if cursor.goto_parent() {
                CursorStep::LeaveParent
            } else {
                CursorStep::Done
            }
        }
    }
}

impl<'tree, I, V> PreorderWalkServicePort
    for TsYamlPreorderWalkService<'_, TsYamlTreeService<'tree, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<YamlNode<'tree>>,
{
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let root_bits = self.tree.kind_bits_of(root.inner);
        let root_leave = match self.visitor.interest(root_bits) {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => FrameLeave::None,
            NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                if self.visitor.enter(root, self.tree.facts_of(root))? != WalkDecision::Descend {
                    return Ok(());
                }
                FrameLeave::Leave(root)
            }
        };

        let tables = self.tree.tables;
        let comment_id = tables.comment_kind_id.0;
        let mut cursor = root.inner.walk();
        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        stack.push(root_leave);
        let mut step = WalkStep::Descend;

        loop {
            match advance_cursor(&mut cursor, &mut step) {
                CursorStep::AtNode => {}
                CursorStep::LeaveParent => {
                    if let Some(FrameLeave::Leave(leaving)) = stack.pop() {
                        self.visitor.leave(leaving);
                    }
                    if stack.is_empty() {
                        return Ok(());
                    }
                    continue;
                }
                CursorStep::Done => return Ok(()),
            }
            let ts_node = cursor.node();
            let raw_id = ts_node.kind_id();
            if !ts_node.is_named() || raw_id == comment_id {
                step = WalkStep::Advance;
                continue;
            }
            let kind_idx = usize::from(raw_id);
            let Some(&MappedNode::Known(node_kind)) = tables.node_by_id.get(kind_idx) else {
                step = WalkStep::Advance;
                continue;
            };
            let bits = syntax_types::kind_bits(Kind::Node(node_kind));
            let leaf = match tables.leaf_by_id.get(kind_idx) {
                Some(&flag) => flag,
                None => Flag::Lowered,
            };
            let interest = self.visitor.interest(bits);

            if interest == NodeInterest::SkipSubtree
                || (leaf == Flag::Raised
                    && matches!(
                        interest,
                        NodeInterest::DescendOnly | NodeInterest::AncestorsOnly
                    ))
            {
                step = WalkStep::Advance;
                continue;
            }
            if interest == NodeInterest::DescendOnly {
                stack.push(FrameLeave::None);
                step = WalkStep::Descend;
                continue;
            }

            let field = cursor.field_id().map_or(FieldCode::NO_FIELD, |fid| {
                tables
                    .field_by_ts_id
                    .get(NonZeroUsize::from(fid).get())
                    .copied()
                    .unwrap_or(FieldCode::NO_FIELD)
            });
            let yaml_node = YamlNode {
                inner: ts_node,
                field,
            };
            let facts = NodeFacts {
                kind: bits,
                field,
                tag: OperatorTag::Absent,
                span: schemas::node_span(ts_node, self.tree.bom, self.tree.source_len),
            };
            if leaf == Flag::Raised {
                self.visitor.visit_leaf(yaml_node, facts)?;
                step = WalkStep::Advance;
            } else if self.visitor.enter(yaml_node, facts)? == WalkDecision::Descend {
                stack.push(FrameLeave::Leave(yaml_node));
                step = WalkStep::Descend;
            } else {
                step = WalkStep::Advance;
            }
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
        }
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.facts_of(node)
    }

    #[inline]
    fn is_leaf(&self, node: Self::Node) -> Flag {
        match self.tables.leaf_by_id.get(usize::from(node.inner.kind_id())) {
            Some(&flag) => flag,
            None => Flag::Lowered,
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        let comment_id = self.tables.comment_kind_id.0;
        let mut prev = node.inner.prev_named_sibling();
        while let Some(cand) = prev {
            if cand.kind_id() != comment_id
                && matches!(schemas::kind_of(cand, self.tables), MappedNode::Known(_))
            {
                break;
            }
            prev = cand.prev_named_sibling();
        }
        let mut next = node.inner.next_named_sibling();
        while let Some(cand) = next {
            if cand.kind_id() != comment_id
                && matches!(schemas::kind_of(cand, self.tables), MappedNode::Known(_))
            {
                break;
            }
            next = cand.next_named_sibling();
        }
        match (prev.is_some(), next.is_some()) {
            (true, true) => SiblingEdges::Both,
            (false, true) => SiblingEdges::NoPrev,
            (true, false) => SiblingEdges::NoNext,
            (false, false) => SiblingEdges::Neither,
        }
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        let YamlNode { .. } = node;
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        let comment_id = self.tables.comment_kind_id.0;
        let mut cursor = node.inner.walk();
        if !cursor.goto_first_child() {
            return;
        }
        loop {
            let child = cursor.node();
            if child.is_named()
                && child.kind_id() != comment_id
                && matches!(schemas::kind_of(child, self.tables), MappedNode::Known(_))
            {
                let field = cursor.field_id().map_or(FieldCode::NO_FIELD, |fid| {
                    self.tables
                        .field_by_ts_id
                        .get(NonZeroUsize::from(fid).get())
                        .copied()
                        .unwrap_or(FieldCode::NO_FIELD)
                });
                out.push(YamlNode {
                    inner: child,
                    field,
                });
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        let Some(&MappedTsField::Present(ts_field_id)) =
            self.tables.ts_field_by_code.get(usize::from(field.0))
        else {
            return;
        };
        let comment_id = self.tables.comment_kind_id.0;
        let mut cursor = node.inner.walk();
        for child in node.inner.children_by_field_id(ts_field_id, &mut cursor) {
            if child.is_named()
                && child.kind_id() != comment_id
                && matches!(schemas::kind_of(child, self.tables), MappedNode::Known(_))
            {
                out.push(YamlNode {
                    inner: child,
                    field,
                });
            }
        }
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let Some(&MappedTsField::Present(ts_field_id)) =
            self.tables.ts_field_by_code.get(usize::from(field.0))
        else {
            return FieldChild::Absent;
        };
        let comment_id = self.tables.comment_kind_id.0;
        let mut cursor = node.inner.walk();
        let mut matched = SingleMatch::Absent;
        for child in node.inner.children_by_field_id(ts_field_id, &mut cursor) {
            if !child.is_named()
                || child.kind_id() == comment_id
                || !matches!(schemas::kind_of(child, self.tables), MappedNode::Known(_))
            {
                continue;
            }
            match matched {
                SingleMatch::Absent => {
                    matched = SingleMatch::Single(YamlNode {
                        inner: child,
                        field,
                    });
                }
                SingleMatch::Single(_) => return FieldChild::Multiple,
            }
        }
        match matched {
            SingleMatch::Absent => FieldChild::Absent,
            SingleMatch::Single(single) => FieldChild::Single(single),
        }
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        tokens::direct_tokens(node.inner, self.bom, self.tables, selection, out);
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
                let MappedNode::Known(kind) = schemas::kind_of(node.inner, self.tables) else {
                    return Ok(SyntaxValue::Absent);
                };
                let table = self.pointers.get_or_init(|| {
                    self.instruments.measure(TsYamlPoint::Pointer.into(), || {
                        pointer::collect_pointers(
                            self.root,
                            self.source,
                            self.bom,
                            self.source_len,
                            self.tables,
                        )
                    })
                });
                let key = PointerKey {
                    span: schemas::node_span(node.inner, self.bom, self.source_len),
                    kind,
                };
                Ok(table
                    .by_node
                    .get(&key)
                    .map_or(SyntaxValue::Absent, |ptr| SyntaxValue::Text(ptr.as_ref().into())))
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

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        let owner_span = schemas::node_span(owner.inner, self.bom, self.source_len);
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
        if self.demand == TokenDemand::NodesOnly {
            Flag::Lowered
        } else {
            self.token_kinds[kind]
        }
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

    fn semantic_edge(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        track_ancestors: Flag,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let YamlNode { .. } = node;
        ancestors.clear();
        match (edge, track_ancestors) {
            (SemanticEdge::Declaration | SemanticEdge::Shadowed, Flag::Raised | Flag::Lowered) => {
                NodeLookup::Absent
            }
        }
    }
}
