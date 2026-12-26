//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over Servo's `cssparser`.

use super::constants::{BOM, CUSTOM_PROPERTY_PREFIX, WALK_STACK_INIT_CAP};
use super::passes::parse::ParseArena;
use super::passes::{children, comments, facts, parse};
use super::schemas;
use super::types::{
    AtRuleBody, CssNode, CssNodeRecord, CssPoint, CssSlice, CssSource, CssStorage, CssTreeInput,
    CssViewSpec, DecodedRange, FrameLeave, NodeLink, OpenClosing, SourceLen, SourcePos, StackDepth,
    ValueShape, WalkFrame,
};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, CssFileRecognition, Kind};
use crate::domain::tokens::types::Token as Lexeme;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::OnceCell;
use cssparser::{
    AtRuleParser, BasicParseErrorKind, CowRcStr, DeclarationParser, ParseError, Parser,
    ParserState, QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser,
};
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

/// Internal view-binding contract mapping `CssSessionService` to its borrowed tree view.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed CSS stylesheet.
    type View<'v>: SyntaxTreeServicePort
    where
        'a: 'v;

    /// Bind one parsed stylesheet into the session's associated `SyntaxTreeServicePort`.
    fn view<'v>(&self, spec: CssViewSpec<'v>) -> Self::View<'v>
    where
        'a: 'v;
}

/// Reborrow the CSS session storage for the lifetime of one `cssparser` stylesheet visit.
trait CssparserSessionServicePort {
    /// Scoped `cssparser` callback visitor borrowing this request's source and storage.
    type Visit<'a>
    where
        Self: 'a;

    /// Bind this file's BOM-stripped source and token demand to a live `cssparser` visit.
    fn sheet<'a>(
        &'a mut self,
        source: CssSource<'a>,
        bom: Offset,
        demand: TokenDemand,
    ) -> Self::Visit<'a>;
}

/// Live `cssparser` callback visitor populating the flat arena tree directly in `CssStorage`.
struct CssparserVisit<'a> {
    /// Parse arena and helper methods delegated to `passes::parse`.
    arena: ParseArena<'a>,
}

impl CssparserVisit<'_> {
    /// Parse the entire stylesheet and return the observed lexical `KindMask`.
    fn run_sheet(&mut self, full_len: SourceLen, demand: TokenDemand) -> KindMask {
        self.arena.prepare_root(full_len);
        let mut parser = Parser::new(self.arena.source.0);
        let mut sheet = StyleSheetParser::new(&mut parser, self);
        loop {
            let mark = StackDepth(sheet.parser.arena.storage.open_stack.len());
            let before = schemas::parser_pos(sheet.input);
            let Some(item) = sheet.next() else {
                break;
            };
            let at = schemas::parser_pos(sheet.input);
            if item.is_err() {
                sheet.parser.arena.record_diagnostic(before, at);
            }
            sheet.parser.arena.close_to(mark, at);
        }
        self.arena.finish_root(demand)
    }

    /// Walk declarations and nested rules inside a `{ ... }` rule body.
    fn walk_rules(&mut self, input: &mut Parser<'_>) {
        let mut body = RuleBodyParser::<_, (), ()>::new(input, self);
        loop {
            let mark = StackDepth(body.parser.arena.storage.open_stack.len());
            let before = schemas::parser_pos(body.input);
            let Some(item) = body.next() else {
                break;
            };
            let at = schemas::parser_pos(body.input);
            if item.is_err() {
                body.parser.arena.record_diagnostic(before, at);
            }
            body.parser.arena.close_to(mark, at);
        }
    }
}

impl<'i> QualifiedRuleParser<'i> for CssparserVisit<'_> {
    type Prelude = ();
    type QualifiedRule = ();
    type Error = ();

    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Result<(), ParseError<()>> {
        let at = schemas::parser_pos(input);
        self.arena.open_node(
            Node::QualifiedRule,
            FieldCode::NO_FIELD,
            at,
            NodeOperator::Absent,
            DecodedRange::Absent,
            OpenClosing::AtContent,
        );
        self.arena.open_node(
            Node::Prelude,
            FieldCode::from(Role::Prelude),
            at,
            NodeOperator::Absent,
            DecodedRange::Absent,
            OpenClosing::AtContent,
        );
        self.arena.content_end = at;
        self.arena.walk_components(input);
        self.arena.close_node(self.arena.content_end);
        Ok(())
    }

    fn parse_block(
        &mut self,
        (): (),
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<()>> {
        self.arena.enter_block(input);
        self.walk_rules(input);
        Ok(())
    }
}

impl<'i> AtRuleParser<'i> for CssparserVisit<'_> {
    type Prelude = AtRuleBody;
    type AtRule = ();
    type Error = ();

    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<AtRuleBody, ParseError<()>> {
        Ok(self.arena.parse_at_prelude(CssSlice(name.as_ref()), input))
    }

    fn rule_without_block(&mut self, _prelude: AtRuleBody, _start: &ParserState) -> Result<(), ()> {
        self.arena.mark_cursor_closing();
        Ok(())
    }

    fn parse_block(
        &mut self,
        prelude: AtRuleBody,
        _start: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<(), ParseError<()>> {
        self.arena.enter_block(input);
        match prelude {
            AtRuleBody::Rules => self.walk_rules(input),
            AtRuleBody::Components => self.arena.walk_components(input),
        }
        Ok(())
    }
}

impl<'i> DeclarationParser<'i> for CssparserVisit<'_> {
    type Declaration = ();
    type Error = ();

    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        start: &ParserState,
    ) -> Result<(), ParseError<()>> {
        let begin = input.state();
        if !name.starts_with(CUSTOM_PROPERTY_PREFIX)
            && schemas::declaration_value_shape(input) == ValueShape::HoldsBlock
        {
            return Err(ParseError::from_basic_kind(
                BasicParseErrorKind::UnexpectedToken,
            ));
        }
        input.reset(&begin);
        let decl_start = SourcePos(start.position().byte_index());
        let val_start = SourcePos(begin.position().byte_index());
        let colon_pos = val_start.0.saturating_sub(1);
        let operator = if self.arena.source.0.as_bytes().get(colon_pos) == Some(&b':') {
            NodeOperator::Present {
                kind: syntax_types::kind_bits(Kind::Token(Lexeme::Colon)),
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: schemas::file_offset(self.arena.bom, SourcePos(colon_pos)),
                    end: schemas::file_offset(self.arena.bom, val_start),
                },
            }
        } else {
            NodeOperator::Absent
        };
        let name_range = self.arena.intern_name(CssSlice(name.as_ref()));
        self.arena.open_node(
            Node::Declaration,
            FieldCode::NO_FIELD,
            decl_start,
            operator,
            name_range,
            OpenClosing::AtContent,
        );
        self.arena
            .advance_tokens(val_start, FieldCode::from(Role::Name));
        self.arena.content_end = val_start;
        self.arena.walk_components(input);
        self.arena.close_node(self.arena.content_end);
        Ok(())
    }
}

impl RuleBodyItemParser<'_, (), ()> for CssparserVisit<'_> {
    fn parse_declarations(&self) -> bool {
        true
    }

    fn parse_qualified(&self) -> bool {
        true
    }
}

/// Zero-copy CSS syntax-tree outbound adapter backed by `cssparser`.
#[derive(Clone, Debug)]
pub(super) struct SyntaxTreeCssparserTreeAdapter<I> {
    /// Exclusive measurement kit supplied by the composition root.
    instruments: I,
}

impl<I> SyntaxTreeCssparserTreeAdapter<I>
where
    I: Instruments,
{
    /// Bind worker instruments once at adapter construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> SyntaxTreeOutboundPort for SyntaxTreeCssparserTreeAdapter<I>
where
    I: Instruments,
{
    type Storage = CssStorage;

    fn storage(&self) -> Self::Storage {
        self.instruments
            .measure(CssPoint::Storage.into(), CssStorage::default)
    }

    type Session<'a, C: TreeConsumerServicePort + 'a>
        = CssSessionService<'a, I, C>
    where
        Self: 'a;
}

/// Per-file session borrowing the adapter, engine consumer, and reusable `CssStorage`.
pub(super) struct CssSessionService<'a, I, C> {
    /// Owning adapter carrying instruments.
    adapter: &'a SyntaxTreeCssparserTreeAdapter<I>,
    /// Downstream engine consumer walking the borrowed live tree.
    consumer: &'a mut C,
    /// Reusable worker-local parse arena.
    storage: &'a mut CssStorage,
}

impl<'a, I, C> From<(&'a SyntaxTreeCssparserTreeAdapter<I>, &'a mut C, &'a mut CssStorage)>
    for CssSessionService<'a, I, C>
{
    fn from(
        (adapter, consumer, storage): (
            &'a SyntaxTreeCssparserTreeAdapter<I>,
            &'a mut C,
            &'a mut CssStorage,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer,
            storage,
        }
    }
}

impl<I, C> CssparserSessionServicePort for CssSessionService<'_, I, C> {
    type Visit<'a>
        = CssparserVisit<'a>
    where
        Self: 'a;

    fn sheet<'a>(
        &'a mut self,
        source: CssSource<'a>,
        bom: Offset,
        demand: TokenDemand,
    ) -> Self::Visit<'a> {
        Self::Visit {
            arena: ParseArena::from((&mut *self.storage, source, bom, demand)),
        }
    }
}

impl<'a, I, C> SyntaxTreeViewServicePort<'a> for CssSessionService<'a, I, C>
where
    I: Instruments,
{
    type View<'v>
        = CssTreeService<'v, I>
    where
        'a: 'v;

    fn view<'v>(&self, spec: CssViewSpec<'v>) -> Self::View<'v>
    where
        'a: 'v,
    {
        Self::View::from(CssTreeInput {
            nodes: spec.nodes,
            tokens: spec.tokens,
            decoded_text: spec.decoded_text,
            diagnostics: spec.diagnostics,
            source: spec.source,
            bom: spec.bom,
            demand: spec.demand,
            token_kinds: spec.token_kinds,
            instruments: &self.adapter.instruments,
        })
    }
}

impl<I, C> SyntaxTreeSessionServicePort for CssSessionService<'_, I, C>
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
        if CssFileRecognition::from(file) == CssFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let Ok(full_text) = str::from_utf8(source.into()) else {
            return Err(WalkError::Rejected);
        };
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let bom_len =
            u32::try_from(full_text.len() - body_text.len()).map_err(|_err| WalkError::Library)?;
        let bom = Offset::from(bom_len);

        parse::reset_storage(self.storage);
        let mark = self.adapter.instruments.enter(CssPoint::Parse.into());
        let token_kinds = self
            .sheet(CssSource(body_text), bom, demand)
            .run_sheet(SourceLen(full_text.len()), demand);
        self.adapter.instruments.leave(mark, &[]);

        let walk_result = {
            let view = self.view(CssViewSpec {
                nodes: &self.storage.nodes,
                tokens: &self.storage.tokens,
                decoded_text: CssSlice(self.storage.decoded_text.0.as_str()),
                diagnostics: &self.storage.diagnostics,
                source: CssSource(body_text),
                bom,
                demand,
                token_kinds,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        parse::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one parsed CSS arena.
pub(super) struct CssTreeService<'a, I> {
    /// Borrowed flat preorder node records.
    nodes: &'a [CssNodeRecord],
    /// Borrowed grouped direct tokens.
    tokens: &'a [SyntaxToken],
    /// Borrowed decoded name buffer.
    decoded_text: CssSlice<'a>,
    /// Borrowed syntax recovery diagnostic spans.
    diagnostics: &'a [ByteSpan],
    /// Borrowed UTF-8 stylesheet text after optional BOM.
    source: CssSource<'a>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Caller's lexical token demand.
    demand: TokenDemand,
    /// Exact bitset of lexical token kinds when `demand == WithTokens`.
    token_kinds: KindMask,
    /// Exclusive worker instrumentation kit.
    instruments: &'a I,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
}

impl<'a, I> From<CssTreeInput<'a, I>> for CssTreeService<'a, I> {
    fn from(input: CssTreeInput<'a, I>) -> Self {
        Self {
            nodes: input.nodes,
            tokens: input.tokens,
            decoded_text: input.decoded_text,
            diagnostics: input.diagnostics,
            source: input.source,
            bom: input.bom,
            demand: input.demand,
            token_kinds: input.token_kinds,
            instruments: input.instruments,
            comments: OnceCell::new(),
        }
    }
}

/// Lookup outcome for one `CssNode` inside `CssTreeService::nodes`.
enum ArenaSlot<'a> {
    /// Node index is out of bounds.
    Missing,
    /// Valid arena record reference.
    Found(&'a CssNodeRecord),
}

/// Build `NodeFacts` from one arena record without referencing concrete service types.
#[inline]
fn record_facts(record: &CssNodeRecord) -> NodeFacts {
    let tag = match record.operator {
        NodeOperator::Absent => OperatorTag::Absent,
        NodeOperator::Present { kind, .. } => OperatorTag::Kind(kind),
    };
    NodeFacts {
        kind: syntax_types::kind_bits(Kind::Node(record.kind)),
        field: record.field,
        tag,
        span: record.span,
    }
}

impl<I> CssTreeService<'_, I>
where
    I: Instruments,
{
    /// Fetch the node record for `node` by index.
    #[inline]
    fn record(&self, node: CssNode) -> ArenaSlot<'_> {
        match self
            .nodes
            .get(usize::try_from(node.0).unwrap_or(usize::MAX))
        {
            Some(rec) => ArenaSlot::Found(rec),
            None => ArenaSlot::Missing,
        }
    }
}

/// Bound zero-allocation preorder traversal session over `CssTreeService`.
pub(crate) struct CssPreorderWalkService<'a, T, V> {
    /// Borrowed CSS syntax tree view.
    tree: &'a T,
    /// Engine-owned preorder callback.
    visitor: &'a mut V,
}

impl<'a, T, V> From<(&'a T, &'a mut V)> for CssPreorderWalkService<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self { tree, visitor }
    }
}

impl<I, V> PreorderWalkServicePort for CssPreorderWalkService<'_, CssTreeService<'_, I>, V>
where
    I: Instruments,
    V: PreorderVisitorServicePort<CssNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let root = self.tree.root();
        let ArenaSlot::Found(root_rec) = self.tree.record(root) else {
            return Ok(());
        };
        let root_bits = syntax_types::kind_bits(Kind::Node(root_rec.kind));
        let root_leave = match self.visitor.interest(root_bits) {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => FrameLeave::None,
            NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                if self.visitor.enter(root, record_facts(root_rec))? != WalkDecision::Descend {
                    return Ok(());
                }
                FrameLeave::Leave(root)
            }
        };

        let mut stack = Vec::with_capacity(WALK_STACK_INIT_CAP);
        stack.push(WalkFrame {
            next: root_rec.first_child,
            leave: root_leave,
        });

        while let Some(top) = stack.last_mut() {
            let current = match top.next {
                NodeLink::None => {
                    if let Some(frame) = stack.pop()
                        && let FrameLeave::Leave(leaving) = frame.leave
                    {
                        self.visitor.leave(leaving);
                    }
                    continue;
                }
                NodeLink::Node(node) => node,
            };
            let ArenaSlot::Found(rec) = self.tree.record(current) else {
                top.next = NodeLink::None;
                continue;
            };
            top.next = rec.next_sibling;

            let bits = syntax_types::kind_bits(Kind::Node(rec.kind));
            let is_leaf = if rec.first_child == NodeLink::None {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            let interest = self.visitor.interest(bits);

            if interest == NodeInterest::SkipSubtree
                || (is_leaf == Flag::Raised
                    && matches!(
                        interest,
                        NodeInterest::DescendOnly | NodeInterest::AncestorsOnly
                    ))
            {
                continue;
            }
            if interest == NodeInterest::DescendOnly {
                stack.push(WalkFrame {
                    next: rec.first_child,
                    leave: FrameLeave::None,
                });
                continue;
            }

            let facts = record_facts(rec);
            if is_leaf == Flag::Raised {
                self.visitor.visit_leaf(current, facts)?;
            } else if self.visitor.enter(current, facts)? == WalkDecision::Descend {
                stack.push(WalkFrame {
                    next: rec.first_child,
                    leave: FrameLeave::Leave(current),
                });
            } else {
                // Visitor requested SkipSubtree; sibling iteration continues on current parent frame.
            }
        }
        Ok(())
    }
}

impl<I> SyntaxTreeServicePort for CssTreeService<'_, I>
where
    I: Instruments,
{
    type Node = CssNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = CssPreorderWalkService<'a, Self, V>
    where
        Self: 'a;

    #[inline]
    fn root(&self) -> Self::Node {
        CssNode(0_u32)
    }

    #[inline]
    fn node(&self, node: Self::Node) -> NodeFacts {
        match self.record(node) {
            ArenaSlot::Found(rec) => record_facts(rec),
            ArenaSlot::Missing => NodeFacts {
                kind: syntax_types::kind_bits(Kind::Extra(Extra::Error)),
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
    fn is_leaf(&self, node: Self::Node) -> Flag {
        match self.record(node) {
            ArenaSlot::Found(rec) if rec.first_child == NodeLink::None => Flag::Raised,
            ArenaSlot::Found(_) | ArenaSlot::Missing => Flag::Lowered,
        }
    }

    #[inline]
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        children::sibling_edges(self.nodes, node)
    }

    #[inline]
    fn operator(&self, node: Self::Node) -> NodeOperator {
        match self.record(node) {
            ArenaSlot::Found(rec) => rec.operator,
            ArenaSlot::Missing => NodeOperator::Absent,
        }
    }

    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        children::push_children(self.nodes, node, out);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        children::push_field_children(self.nodes, node, field, out);
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        children::find_field_child(self.nodes, node, field)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        if self.demand == TokenDemand::NodesOnly {
            return;
        }
        children::push_selected_tokens(self.nodes, self.tokens, node, selection, out);
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let ArenaSlot::Found(rec) = self.record(node) else {
            return Ok(SyntaxValue::Absent);
        };
        Ok(
            facts::node_fact(rec, self.decoded_text, self.source, self.bom, property)
                .unwrap_or(SyntaxValue::Absent),
        )
    }

    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let ArenaSlot::Found(rec) = self.record(owner) else {
            return Ok(SyntaxValue::Absent);
        };
        if token.span.start < rec.span.start || token.span.end > rec.span.end {
            return Ok(SyntaxValue::Absent);
        }
        Ok(
            facts::token_fact(token, self.source, self.bom, property)
                .unwrap_or(SyntaxValue::Absent),
        )
    }

    fn semantic_diagnostics(&self, out: &mut Vec<ByteSpan>) {
        out.clear();
        out.extend_from_slice(self.diagnostics);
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
            self.instruments.measure(CssPoint::Comments.into(), || {
                comments::collect_comments(self.source, self.bom)
            })
        })
    }

    #[inline]
    fn logical_line_end(&self, offset: Offset) -> Offset {
        comments::logical_line_end(self.source, self.bom, offset)
    }

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        let CssNode(_) = entry;
        Err(WalkError::Unsupported)
    }

    fn semantic_edge(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        track_ancestors: Flag,
        ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        let CssNode(_) = node;
        if track_ancestors == Flag::Raised {
            ancestors.clear();
        }
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => NodeLookup::Absent,
        }
    }
}
