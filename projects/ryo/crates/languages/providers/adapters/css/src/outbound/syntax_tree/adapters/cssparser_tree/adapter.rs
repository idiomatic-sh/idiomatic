//! Zero-copy `SyntaxTreeServicePort` and `PreorderWalkServicePort` over Servo's `cssparser`.

use super::constants::{BOM, PROVIDER_IDENTITY};
use super::passes::children::{self, CssPreorderStack, CssWalkEvent};
use super::passes::parse::ParseArena;
use super::passes::{comments, expr_key, facts, parse, tokens};
use super::schemas;
use super::types::{
    AtRuleBody, CssNode, CssNodeRecord, CssParseView, CssPoint, CssSlice, CssSource, CssStorage,
    CssTextBuffer, CssTreeInput, ExprKeyScratch, FrameLeave, LazyCssTokens, NodeLink, SourceLen,
    StackDepth,
};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, CssFileRecognition, Kind};
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use core::cell::{OnceCell, RefCell};
use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser,
};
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

/// Internal view-binding contract mapping `CssSessionService` to its borrowed `SyntaxTreeServicePort`.
trait SyntaxTreeViewServicePort<'a> {
    /// Borrowed read-only syntax tree implementation for one parsed CSS stylesheet.
    type View<'v>: SyntaxTreeServicePort
    where
        'a: 'v;

    /// Construct a borrowed read-only syntax-tree view over one parsed CSS arena.
    fn view<'v>(&self, parsed: CssParseView<'v>) -> Self::View<'v>
    where
        'a: 'v;
}

/// Reborrow the CSS session storage for the lifetime of one `cssparser` stylesheet visit.
trait CssparserSessionServicePort {
    /// Scoped `cssparser` callback visitor borrowing this request's source and storage.
    type Visit<'a>
    where
        Self: 'a;

    /// Bind this file's BOM-stripped source to a live `cssparser` visit.
    fn sheet<'a>(&'a mut self, source: CssSource<'a>, bom: Offset) -> Self::Visit<'a>;
}

/// Live `cssparser` callback visitor populating the flat arena tree directly in `CssStorage`.
struct CssparserVisit<'a> {
    /// Parse arena and helper methods delegated to `passes::parse`.
    arena: ParseArena<'a>,
}

impl CssparserVisit<'_> {
    /// Parse the entire stylesheet AST without tokenizing.
    fn run_sheet(&mut self, full_len: SourceLen) {
        self.arena.prepare_root(full_len);
        let mut parser = Parser::new(self.arena.source.0);
        let mut sheet = StyleSheetParser::new(&mut parser, self);
        loop {
            let mark = StackDepth(sheet.parser.arena.storage.open_stack.len());
            let before = schemas::parser_pos(sheet.input);
            let Some(item) = sheet.next() else { break };
            let at = schemas::parser_pos(sheet.input);
            if item.is_err() {
                sheet.parser.arena.record_diagnostic(before, at);
            }
            sheet.parser.arena.close_to(mark, at);
        }
        self.arena.finish_root();
    }
    /// Walk declarations and nested rules inside a `{ ... }` rule body.
    fn walk_rules(&mut self, input: &mut Parser<'_>) {
        let mut body = RuleBodyParser::<_, (), ()>::new(input, self);
        loop {
            let mark = StackDepth(body.parser.arena.storage.open_stack.len());
            let before = schemas::parser_pos(body.input);
            let Some(item) = body.next() else { break };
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
        self.arena.parse_qualified_prelude(input);
        Ok(())
    }
    fn parse_block(
        &mut self,
        (): (),
        _: &ParserState,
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
    fn rule_without_block(&mut self, _: AtRuleBody, _: &ParserState) -> Result<(), ()> {
        self.arena.mark_cursor_closing();
        Ok(())
    }
    fn parse_block(
        &mut self,
        prelude: AtRuleBody,
        _: &ParserState,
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
        self.arena
            .parse_declaration_value(CssSlice(name.as_ref()), input, start)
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
            .measure(CssPoint::Storage.into(), schemas::new_storage)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.instruments
            .measure(CssPoint::Capabilities.into(), facts::capabilities)
    }

    fn provider_identity(&self) -> NameText<'static> {
        self.instruments
            .measure(CssPoint::ProviderIdentity.into(), || {
                NameText::from(PROVIDER_IDENTITY)
            })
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

impl<'a, I, C>
    From<(
        &'a SyntaxTreeCssparserTreeAdapter<I>,
        TreeSessionContext<'a, C, CssStorage>,
    )> for CssSessionService<'a, I, C>
{
    fn from(
        (adapter, state): (
            &'a SyntaxTreeCssparserTreeAdapter<I>,
            TreeSessionContext<'a, C, CssStorage>,
        ),
    ) -> Self {
        Self {
            adapter,
            consumer: state.consumer,
            storage: state.storage,
        }
    }
}

impl<I, C> CssparserSessionServicePort for CssSessionService<'_, I, C> {
    type Visit<'a>
        = CssparserVisit<'a>
    where
        Self: 'a;

    fn sheet<'a>(&'a mut self, source: CssSource<'a>, bom: Offset) -> Self::Visit<'a> {
        Self::Visit {
            arena: ParseArena::from((&mut *self.storage, source, bom)),
        }
    }
}

impl<'a, I: Instruments, C> SyntaxTreeViewServicePort<'a> for CssSessionService<'a, I, C> {
    type View<'v>
        = CssTreeService<'v, I>
    where
        'a: 'v;

    fn view<'v>(&self, parsed: CssParseView<'v>) -> Self::View<'v>
    where
        'a: 'v,
    {
        Self::View::from(CssTreeInput {
            nodes: parsed.nodes,
            decoded_text: parsed.decoded_text,
            diagnostics: parsed.diagnostics,
            expr_key_pool: parsed.expr_key_pool,
            source: parsed.source,
            bom: parsed.bom,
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
    ) -> Result<SyntaxAcceptance, WalkError> {
        if CssFileRecognition::from(file) == CssFileRecognition::Unsupported {
            return Err(WalkError::Unsupported);
        }
        let Ok(full_text) = str::from_utf8(source.into()) else {
            return Err(WalkError::Rejected);
        };
        if u32::try_from(full_text.len()).is_err() {
            return Err(WalkError::Library);
        }
        let body_text = full_text.strip_prefix(BOM).unwrap_or(full_text);
        let Ok(bom_len) = u32::try_from(full_text.len() - body_text.len()) else {
            return Err(WalkError::Library);
        };
        let bom = Offset::from(bom_len);

        parse::reset_storage(self.storage);
        let mark = self.adapter.instruments.enter(CssPoint::Parse.into());
        self.sheet(CssSource(body_text), bom)
            .run_sheet(SourceLen(full_text.len()));
        self.adapter.instruments.leave(mark, &[]);

        let mut local_storage = core::mem::replace(&mut *self.storage, schemas::new_storage());
        let walk_result = {
            let view = self.view(CssParseView {
                nodes: &local_storage.nodes,
                decoded_text: CssSlice(local_storage.decoded_text.0.as_str()),
                diagnostics: &local_storage.diagnostics,
                expr_key_pool: &mut local_storage.expr_key_pool,
                source: CssSource(body_text),
                bom,
            });
            C::Walk::from((&mut *self.consumer, &view)).run()
        };
        *self.storage = local_storage;
        parse::reset_storage(self.storage);
        walk_result?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

/// Read-only zero-copy `SyntaxTreeServicePort` view over one parsed CSS arena.
pub(super) struct CssTreeService<'a, I> {
    /// Borrowed flat preorder node records.
    nodes: &'a [CssNodeRecord],
    /// Borrowed decoded name buffer.
    decoded_text: CssSlice<'a>,
    /// Borrowed syntax recovery diagnostic spans.
    diagnostics: &'a [ByteSpan],
    /// Borrowed reusable pool of expression-key normalization scratch buffers.
    expr_key_pool: RefCell<&'a mut Vec<ExprKeyScratch>>,
    /// Borrowed UTF-8 stylesheet text after optional BOM.
    source: CssSource<'a>,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Exclusive worker instrumentation kit.
    instruments: &'a I,
    /// Lazily materialized per-node direct lexical tokens and token-kind bitset.
    lazy_tokens: OnceCell<LazyCssTokens>,
    /// Lazily materialized file comments in byte order.
    comments: OnceCell<Box<[RawComment]>>,
}

impl<'a, I> From<CssTreeInput<'a, I>> for CssTreeService<'a, I> {
    fn from(input: CssTreeInput<'a, I>) -> Self {
        Self {
            nodes: input.nodes,
            decoded_text: input.decoded_text,
            diagnostics: input.diagnostics,
            expr_key_pool: RefCell::new(input.expr_key_pool),
            source: input.source,
            bom: input.bom,
            instruments: input.instruments,
            lazy_tokens: OnceCell::new(),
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

impl<I> CssTreeService<'_, I>
where
    I: Instruments,
{
    /// Fetch the node record for `node` by index.
    #[inline]
    fn record(&self, node: CssNode) -> ArenaSlot<'_> {
        match self.nodes.get(schemas::u32_to_usize(node.0)) {
            Some(rec) => ArenaSlot::Found(rec),
            None => ArenaSlot::Missing,
        }
    }

    /// Pop one reusable `ExprKeyScratch` without holding a `RefCell` borrow across user callbacks.
    #[inline]
    fn take_expr_key_scratch(&self) -> ExprKeyScratch {
        self.expr_key_pool
            .borrow_mut()
            .pop()
            .unwrap_or_else(|| ExprKeyScratch {
                buf: CssTextBuffer(String::new()),
                delims: Vec::new(),
            })
    }

    /// Return `scratch` to the worker-local pool with bounded retained capacity.
    #[inline]
    fn restore_expr_key_scratch(&self, scratch: ExprKeyScratch) {
        parse::restore_expr_key_scratch(&mut self.expr_key_pool.borrow_mut(), scratch);
    }

    /// Lazily materialize per-node direct tokens and token-kind bitset on first token query.
    fn lazy_tokens(&self) -> &LazyCssTokens {
        self.lazy_tokens.get_or_init(|| {
            self.instruments.measure(CssPoint::Tokens.into(), || {
                tokens::collect_tokens(self.nodes, self.source, self.bom)
            })
        })
    }
}

/// Bound zero-allocation preorder traversal session over `CssTreeService`.
pub(super) struct CssPreorderWalkService<'a, T, V> {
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
        let mut entered_structural = Flag::Lowered;
        let root_bits = syntax_types::kind_bits(Kind::Node(root_rec.kind));
        let root_interest = self.visitor.interest(root_bits);
        let root_leave = match root_interest {
            NodeInterest::SkipSubtree => return Ok(()),
            NodeInterest::DescendOnly => FrameLeave::None,
            NodeInterest::AncestorsOnly if root_rec.first_child == NodeLink::None => return Ok(()),
            NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                let decision = if root_interest == NodeInterest::AncestorsOnly {
                    self.visitor.enter_ancestor(root, root_bits)?
                } else {
                    self.visitor.enter(root, children::record_facts(root_rec))?
                };
                match decision {
                    WalkDecision::Descend => FrameLeave::Leave(root),
                    WalkDecision::DescendStructuralOnly => {
                        entered_structural = Flag::Raised;
                        FrameLeave::LeaveStructural(root)
                    }
                    WalkDecision::SkipSubtree => return Ok(()),
                }
            }
        };
        let mut stack = CssPreorderStack::new(self.tree.nodes, root_rec.first_child, root_leave);
        if entered_structural == Flag::Raised {
            stack.enter_structural();
        }
        loop {
            match stack.next_event() {
                CssWalkEvent::Done => break,
                CssWalkEvent::Leave(leaving) => self.visitor.leave(leaving),
                CssWalkEvent::Node { node, record } => {
                    let bits = syntax_types::kind_bits(Kind::Node(record.kind));
                    let is_leaf = if record.first_child == NodeLink::None {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    };
                    let interest = if stack.in_structural_only() == Flag::Raised {
                        self.visitor.structural_interest(bits)
                    } else {
                        self.visitor.interest(bits)
                    };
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
                        stack.push(record.first_child, FrameLeave::None);
                        continue;
                    }
                    if is_leaf == Flag::Raised {
                        self.visitor
                            .visit_leaf(node, children::record_facts(record))?;
                    } else {
                        let decision = if interest == NodeInterest::AncestorsOnly {
                            self.visitor.enter_ancestor(node, bits)?
                        } else {
                            self.visitor.enter(node, children::record_facts(record))?
                        };
                        match decision {
                            WalkDecision::Descend => {
                                stack.push(record.first_child, FrameLeave::Leave(node));
                            }
                            WalkDecision::DescendStructuralOnly => {
                                stack.enter_structural();
                                stack.push(record.first_child, FrameLeave::LeaveStructural(node));
                            }
                            WalkDecision::SkipSubtree => {}
                        }
                    }
                }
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
            ArenaSlot::Found(rec) => children::record_facts(rec),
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

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        children::push_children(self.nodes, node, &mut out.0);
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        children::push_field_children(self.nodes, node, field, &mut out.0);
    }

    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        children::find_field_child(self.nodes, node, field)
    }

    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        let lazy = self.lazy_tokens();
        children::push_selected_tokens(&lazy.ranges, &lazy.tokens, node, selection, &mut out.0);
    }

    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let ArenaSlot::Found(rec) = self.record(node) else {
            return Ok(SyntaxValue::Absent);
        };
        if property == SyntaxProperty::ExpressionKey {
            let mut scratch = self.take_expr_key_scratch();
            let val = expr_key::node_expression_key(rec, self.source, self.bom, &mut scratch)
                .unwrap_or(SyntaxValue::Absent);
            self.restore_expr_key_scratch(scratch);
            return Ok(val);
        }
        Ok(
            match facts::borrowed_node_text(rec, self.decoded_text, property) {
                Ok(text) => SyntaxValue::Text(text.0.into()),
                Err(_) => SyntaxValue::Absent,
            },
        )
    }

    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if facts::is_supported_property(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let ArenaSlot::Found(rec) = self.record(node) else {
            return Ok(SyntaxFactBytes::Absent);
        };
        if property == SyntaxProperty::ExpressionKey {
            let mut scratch = self.take_expr_key_scratch();
            let outcome =
                match expr_key::write_node_expression_key(rec, self.source, self.bom, &mut scratch)
                {
                    Ok(trimmed) => Ok(SyntaxFactBytes::from(trimmed.0)),
                    Err(_) => Ok(SyntaxFactBytes::Absent),
                };
            self.restore_expr_key_scratch(scratch);
            return outcome;
        }
        match facts::borrowed_node_text(rec, self.decoded_text, property) {
            Ok(text) => Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                text.0.as_bytes(),
            ))),
            Err(_) => Ok(SyntaxFactBytes::Absent),
        }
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

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
        out.0.extend_from_slice(self.diagnostics);
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        if span.start > span.end {
            out.0.clear();
            return;
        }
        ryo_language::collect_tree_tokens!(self, node, selection, out);
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        ryo_language::collect_tree_tokens!(self, self.root(), selection, out);
    }
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
    }
    #[inline]
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.lazy_tokens().token_kinds[kind]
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
    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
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
        let CssNode(_) = entry;
        Err(WalkError::Unsupported)
    }
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        let CssNode(_) = node;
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
        let CssNode(_) = node;
        match edge {
            SemanticEdge::Declaration | SemanticEdge::Shadowed => Flag::Lowered,
        }
    }
}
