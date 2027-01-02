//! Single-pass `cssparser` stylesheet parsing helpers operating on reusable `CssStorage`.

use super::super::constants::{
    CUSTOM_PROPERTY_PREFIX, EMPTY_SUFFIX, SOFT_CAP_EXPR_DELIMS, SOFT_CAP_EXPR_KEY_BYTES,
    SOFT_CAP_EXPR_KEY_SLOTS, SOFT_CAP_NODES, SOFT_CAP_TEXT_BYTES,
};
use super::super::schemas;
use super::super::types::{
    AtRuleBody, ComponentStep, CssNode, CssNodeRecord, CssSlice, CssSource, CssStorage,
    DecodedRange, ExprKeyScratch, NodeLink, OpenClosing, OpenFrame, SourceLen, SourcePos,
    StackDepth, TextBytePos, ValueShape,
};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as Lexeme;
use cssparser::{BasicParseErrorKind, ParseError, ParseErrorKind, Parser, ParserState, Token};
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Return `scratch` to `pool` with bounded retained capacity.
#[inline]
pub(in super::super) fn restore_expr_key_scratch(
    pool: &mut Vec<ExprKeyScratch>,
    mut scratch: ExprKeyScratch,
) {
    scratch.buf.0.clear();
    scratch.delims.clear();
    if scratch.buf.0.capacity() > SOFT_CAP_EXPR_KEY_BYTES {
        scratch.buf.0.shrink_to(SOFT_CAP_EXPR_KEY_BYTES);
    }
    if scratch.delims.capacity() > SOFT_CAP_EXPR_DELIMS {
        scratch.delims.shrink_to(SOFT_CAP_EXPR_DELIMS);
    }
    if pool.len() < SOFT_CAP_EXPR_KEY_SLOTS {
        pool.push(scratch);
    }
}

/// Reset worker storage between files while keeping capacities bounded.
pub(in super::super) fn reset_storage(storage: &mut CssStorage) {
    storage.nodes.clear();
    storage.decoded_text.0.clear();
    storage.open_stack.clear();
    storage.diagnostics.clear();
    storage.nodes.shrink_to(SOFT_CAP_NODES);
    storage.decoded_text.0.shrink_to(SOFT_CAP_TEXT_BYTES);
    storage.open_stack.shrink_to(64);
    storage.diagnostics.shrink_to(64);
    storage.expr_key_pool.truncate(SOFT_CAP_EXPR_KEY_SLOTS);
    storage.expr_key_pool.shrink_to(SOFT_CAP_EXPR_KEY_SLOTS);
    for scratch in &mut storage.expr_key_pool {
        scratch.buf.0.clear();
        scratch.delims.clear();
        scratch.buf.0.shrink_to(SOFT_CAP_EXPR_KEY_BYTES);
        scratch.delims.shrink_to(SOFT_CAP_EXPR_DELIMS);
    }
}

/// Mutable arena cursor owned by the adapter's live `cssparser` visit.
pub(in super::super) struct ParseArena<'a> {
    /// Reusable worker arena.
    pub storage: &'a mut CssStorage,
    /// Borrowed UTF-8 stylesheet slice after any leading BOM.
    pub source: CssSource<'a>,
    /// Leading BOM byte length.
    pub bom: Offset,
    /// Furthest source byte offset reached by opened or closed constructs.
    pub cursor: SourcePos,
    /// End of the last significant component seen in the current construct.
    pub content_end: SourcePos,
}

impl<'a> From<(&'a mut CssStorage, CssSource<'a>, Offset)> for ParseArena<'a> {
    fn from((storage, source, bom): (&'a mut CssStorage, CssSource<'a>, Offset)) -> Self {
        Self {
            storage,
            source,
            bom,
            cursor: SourcePos(0),
            content_end: SourcePos(0),
        }
    }
}

/// Result of scanning forward for the first non-trivia token in a prelude.
enum FirstNonTrivia {
    /// Only whitespace/comments or EOF remain.
    Exhausted,
    /// First non-trivia token starts at this offset.
    At(SourcePos),
}

/// Expected closing delimiter for an open nested component block on the explicit worklist stack.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockClose {
    /// Expects `)`.
    Paren,
    /// Expects `]`.
    Square,
    /// Expects `}`.
    Curly,
}

/// Marker returned inside `parse_nested_block` so `cssparser` skips to the matching block end in one pass.
enum SkipBlock {
    /// Block skipped; outer parser is now positioned immediately after the closing delimiter.
    Done,
}

/// Active cursor state for single-loop component walking across outer and nested blocks.
enum ComponentCursor<'a> {
    /// Reading directly from the caller's outer `cssparser::Parser`.
    Outer,
    /// Iteratively walking the interior and closing delimiter of a top-level nested block.
    Inner {
        /// Bounded slice parser over `self.source[shift..slice_end]`.
        parser: Parser<'a>,
        /// Current slice base offset inside `self.source`.
        shift: SourcePos,
        /// Exclusive end offset immediately after the top-level nested block.
        slice_end: SourcePos,
    },
}

/// Map an opening CSS block token to its expected closing delimiter.
#[inline]
const fn opening_block_close(token: &Token<'_>) -> BlockClose {
    match token {
        Token::SquareBracketBlock => BlockClose::Square,
        Token::CurlyBracketBlock => BlockClose::Curly,
        Token::Function(_)
        | Token::ParenthesisBlock
        | Token::Ident(_)
        | Token::AtKeyword(_)
        | Token::Hash(_)
        | Token::IDHash(_)
        | Token::QuotedString(_)
        | Token::UnquotedUrl(_)
        | Token::Delim(_)
        | Token::Number { .. }
        | Token::Percentage { .. }
        | Token::Dimension { .. }
        | Token::WhiteSpace(_)
        | Token::Comment(_)
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch
        | Token::CDO
        | Token::CDC
        | Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => BlockClose::Paren,
    }
}

/// Whether `token` matches the top expected closing delimiter on `stack`.
#[inline]
fn matches_top_close(token: &Token<'_>, stack: &[BlockClose]) -> Flag {
    if matches!(
        (token, stack.last()),
        (Token::CloseParenthesis, Some(BlockClose::Paren))
            | (Token::CloseSquareBracket, Some(BlockClose::Square))
            | (Token::CloseCurlyBracket, Some(BlockClose::Curly))
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

impl ParseArena<'_> {
    /// Initialize the root `Stylesheet` record.
    pub(in super::super) fn prepare_root(&mut self, full_len: SourceLen) {
        let root_span = ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(schemas::usize_to_u32(full_len.0)),
        };
        let root = CssNode(0_u32);
        self.storage.nodes.push(CssNodeRecord {
            kind: Node::Stylesheet,
            field: FieldCode::NO_FIELD,
            span: root_span,
            operator: NodeOperator::Absent,
            name: DecodedRange::Absent,
            first_child: NodeLink::None,
            last_child: NodeLink::None,
            prev_sibling: NodeLink::None,
            next_sibling: NodeLink::None,
        });
        self.storage.open_stack.push(OpenFrame {
            node: root,
            kind: Node::Stylesheet,
            closing: OpenClosing::AtCursor,
        });
    }

    /// Finalize root parsing state without performing any lexical tokenization.
    pub(in super::super) fn finish_root(&mut self) {
        self.cursor = self.cursor.max(SourcePos(self.source.0.len()));
        self.storage.open_stack.clear();
        if self.storage.open_stack.capacity() > 64_usize {
            self.storage.open_stack.shrink_to(64_usize);
        }
    }
    /// Record a syntax recovery diagnostic span.
    pub(in super::super) fn record_diagnostic(&mut self, before: SourcePos, after: SourcePos) {
        self.storage.diagnostics.push(ByteSpan {
            start: schemas::file_offset(self.bom, before),
            end: schemas::file_offset(self.bom, after),
        });
    }

    /// Mark the top open frame to close at the parser cursor after its delimiter.
    pub(in super::super) fn mark_cursor_closing(&mut self) {
        if let Some(rule) = self.storage.open_stack.last_mut() {
            rule.closing = OpenClosing::AtCursor;
        }
    }

    /// Advance the high-water source cursor without tokenizing.
    #[inline]
    pub(in super::super) fn advance_cursor(&mut self, to: SourcePos) {
        if to > self.cursor {
            self.cursor = to;
        }
    }

    /// Record a decoded static name in `decoded_text` and return its byte range.
    pub(in super::super) fn intern_name(&mut self, name: CssSlice<'_>) -> DecodedRange {
        let start = TextBytePos(schemas::usize_to_u32(self.storage.decoded_text.0.len()));
        self.storage.decoded_text.0.push_str(name.0);
        let end = TextBytePos(schemas::usize_to_u32(self.storage.decoded_text.0.len()));
        DecodedRange::Present { start, end }
    }

    /// Open a new child production under the top open frame.
    pub(in super::super) fn open_node(
        &mut self,
        kind: Node,
        field: FieldCode,
        at: SourcePos,
        operator: NodeOperator,
        name: DecodedRange,
        closing: OpenClosing,
    ) {
        self.advance_cursor(at);
        let node = CssNode(schemas::usize_to_u32(self.storage.nodes.len()));
        let parent_node = self.storage.open_stack.last().map(|frame| frame.node);
        let prev_sibling = parent_node
            .and_then(|parent| {
                self.storage
                    .nodes
                    .get(schemas::u32_to_usize(parent.0))
                    .map(|rec| rec.last_child)
            })
            .unwrap_or(NodeLink::None);

        let start_off = schemas::file_offset(self.bom, at);
        self.storage.nodes.push(CssNodeRecord {
            kind,
            field,
            span: ByteSpan {
                start: start_off,
                end: start_off,
            },
            operator,
            name,
            first_child: NodeLink::None,
            last_child: NodeLink::None,
            prev_sibling,
            next_sibling: NodeLink::None,
        });

        if let NodeLink::Node(prev) = prev_sibling
            && let Some(prev_rec) = self.storage.nodes.get_mut(schemas::u32_to_usize(prev.0))
        {
            prev_rec.next_sibling = NodeLink::Node(node);
        }
        if let Some(parent) = parent_node
            && let Some(parent_rec) = self.storage.nodes.get_mut(schemas::u32_to_usize(parent.0))
        {
            if parent_rec.first_child == NodeLink::None {
                parent_rec.first_child = NodeLink::Node(node);
            }
            parent_rec.last_child = NodeLink::Node(node);
        }

        self.storage.open_stack.push(OpenFrame {
            node,
            kind,
            closing,
        });
    }

    /// Close the top open production at `at`.
    pub(in super::super) fn close_node(&mut self, at: SourcePos) {
        let end = at.max(self.cursor);
        self.advance_cursor(end);
        if let Some(frame) = self.storage.open_stack.pop()
            && let Some(rec) = self
                .storage
                .nodes
                .get_mut(schemas::u32_to_usize(frame.node.0))
        {
            rec.span.end = schemas::file_offset(self.bom, end);
        }
    }

    /// Close open productions down to stack depth `mark`.
    pub(in super::super) fn close_to(&mut self, mark: StackDepth, at: SourcePos) {
        while self.storage.open_stack.len() > mark.0 {
            let end = match self.storage.open_stack.last().map(|frame| frame.closing) {
                Some(OpenClosing::AtCursor) => at,
                Some(OpenClosing::AtContent) | None => self.content_end,
            };
            self.close_node(end);
            self.content_end = end;
        }
    }

    /// Enter a `{ ... }` rule block node on the current qualified rule or at-rule.
    pub(in super::super) fn enter_block(&mut self, input: &Parser<'_>) {
        self.mark_cursor_closing();
        let after_brace = schemas::parser_pos(input);
        let candidate = after_brace.0.saturating_sub(1);
        let brace = if self.source.0.as_bytes().get(candidate) == Some(&b'{') {
            SourcePos(candidate)
        } else {
            after_brace
        };
        self.open_node(
            Node::Block,
            FieldCode::from(Role::Block),
            brace,
            NodeOperator::Absent,
            DecodedRange::Absent,
            OpenClosing::AtCursor,
        );
        self.advance_cursor(after_brace);
    }

    /// Open a `QualifiedRule` and walk its `Prelude` component values.
    pub(in super::super) fn parse_qualified_prelude(&mut self, input: &mut Parser<'_>) {
        let at = schemas::parser_pos(input);
        self.open_node(
            Node::QualifiedRule,
            FieldCode::NO_FIELD,
            at,
            NodeOperator::Absent,
            DecodedRange::Absent,
            OpenClosing::AtContent,
        );
        self.open_node(
            Node::Prelude,
            FieldCode::from(Role::Prelude),
            at,
            NodeOperator::Absent,
            DecodedRange::Absent,
            OpenClosing::AtContent,
        );
        self.content_end = at;
        self.walk_components(input);
        self.close_node(self.content_end);
    }

    /// Parse one CSS `Declaration` value and populate its flat arena node.
    pub(in super::super) fn parse_declaration_value(
        &mut self,
        name: CssSlice<'_>,
        input: &mut Parser<'_>,
        start: &ParserState,
    ) -> Result<(), ParseError<()>> {
        let begin = input.state();
        if !name.0.starts_with(CUSTOM_PROPERTY_PREFIX)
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
        let operator = if self.source.0.as_bytes().get(colon_pos) == Some(&b':') {
            NodeOperator::Present {
                kind: syntax_types::kind_bits(Kind::Token(Lexeme::Colon)),
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: schemas::file_offset(self.bom, SourcePos(colon_pos)),
                    end: schemas::file_offset(self.bom, val_start),
                },
            }
        } else {
            NodeOperator::Absent
        };
        let name_range = self.intern_name(name);
        self.open_node(
            Node::Declaration,
            FieldCode::NO_FIELD,
            decl_start,
            operator,
            name_range,
            OpenClosing::AtContent,
        );
        self.advance_cursor(val_start);
        self.content_end = val_start;
        self.walk_components(input);
        self.close_node(self.content_end);
        Ok(())
    }

    /// Open an `AtRule` and its optional `Prelude`, returning its expected body grammar.
    pub(in super::super) fn parse_at_prelude(
        &mut self,
        name: CssSlice<'_>,
        input: &mut Parser<'_>,
    ) -> AtRuleBody {
        let at = schemas::parser_pos(input);
        let keyword = self.at_keyword_start(at);
        let name_range = self.intern_name(name);
        self.open_node(
            Node::AtRule,
            FieldCode::NO_FIELD,
            keyword,
            NodeOperator::Absent,
            name_range,
            OpenClosing::AtContent,
        );
        self.advance_cursor(at);
        self.content_end = at;
        if let FirstNonTrivia::At(prelude_start) = Self::first_non_trivia_pos(input) {
            self.open_node(
                Node::Prelude,
                FieldCode::from(Role::Prelude),
                prelude_start,
                NodeOperator::Absent,
                DecodedRange::Absent,
                OpenClosing::AtContent,
            );
            self.content_end = prelude_start;
            self.walk_components(input);
            self.close_node(self.content_end);
        }
        schemas::at_rule_body(name)
    }

    /// Open a `Function` or `SimpleBlock` component node at `start..end`.
    fn open_component_block(
        &mut self,
        step: ComponentStep,
        token: &Token<'_>,
        start: SourcePos,
        end: SourcePos,
    ) {
        let field = match self.storage.open_stack.last().map(|frame| frame.kind) {
            Some(Node::Declaration | Node::Function) => FieldCode::from(Role::Value),
            Some(
                Node::Stylesheet
                | Node::QualifiedRule
                | Node::AtRule
                | Node::Prelude
                | Node::Block
                | Node::SimpleBlock,
            )
            | None => FieldCode::NO_FIELD,
        };
        if step == ComponentStep::Function {
            let fn_name = if let Token::Function(name) = token {
                self.intern_name(CssSlice(name.as_ref()))
            } else {
                DecodedRange::Absent
            };
            self.open_node(
                Node::Function,
                field,
                start,
                NodeOperator::Absent,
                fn_name,
                OpenClosing::AtCursor,
            );
        } else {
            let open_kind = schemas::token_kind(token);
            let open_span = ByteSpan {
                start: schemas::file_offset(self.bom, start),
                end: schemas::file_offset(self.bom, end),
            };
            self.open_node(
                Node::SimpleBlock,
                field,
                start,
                NodeOperator::Present {
                    kind: syntax_types::kind_bits(open_kind),
                    field: FieldCode::NO_FIELD,
                    span: open_span,
                },
                DecodedRange::Absent,
                OpenClosing::AtCursor,
            );
        }
        self.advance_cursor(end);
    }

    /// Close the active AST node at `end` and advance `content_end`.
    #[inline]
    fn close_and_mark(&mut self, end: SourcePos) {
        self.close_node(end);
        self.content_end = end;
    }

    /// Record a leaf component token (`Broken` or `Content`) and advance `content_end`.
    #[inline]
    fn record_component_token(&mut self, step: ComponentStep, start: SourcePos, end: SourcePos) {
        if step == ComponentStep::Broken {
            self.record_diagnostic(start, end);
        }
        self.content_end = end;
    }

    /// Walk component values inside a prelude, declaration value, function, or simple block.
    pub(in super::super) fn walk_components(&mut self, input: &mut Parser<'_>) {
        let mut stack: Vec<BlockClose> = Vec::with_capacity(8_usize);
        let mut cursor = ComponentCursor::Outer;
        loop {
            match &mut cursor {
                ComponentCursor::Outer => {
                    let start = schemas::parser_pos(input);
                    let Ok(token) = input.next_including_whitespace_and_comments().cloned() else {
                        break;
                    };
                    let end = schemas::parser_pos(input);
                    match schemas::component_step(&token) {
                        ComponentStep::Trivia => {}
                        step @ (ComponentStep::Function | ComponentStep::SimpleBlock) => {
                            self.open_component_block(step, &token, start, end);
                            let nested: Result<(), ParseError<SkipBlock>> = input
                                .parse_nested_block(|_| Err(ParseError::custom(SkipBlock::Done)));
                            let after = schemas::parser_pos(input);
                            if matches!(
                                nested,
                                Err(ParseError {
                                    kind: ParseErrorKind::Custom(SkipBlock::Done),
                                    ..
                                })
                            ) && let Some(slice) = self.source.0.get(end.0..after.0)
                            {
                                stack.clear();
                                stack.push(opening_block_close(&token));
                                cursor = ComponentCursor::Inner {
                                    parser: schemas::make_parser(slice),
                                    shift: end,
                                    slice_end: after,
                                };
                            } else {
                                self.record_diagnostic(start, after);
                                self.close_and_mark(after);
                            }
                        }
                        step @ (ComponentStep::Broken | ComponentStep::Content) => {
                            self.record_component_token(step, start, end);
                        }
                    }
                }
                ComponentCursor::Inner {
                    parser,
                    shift,
                    slice_end,
                } => {
                    let local_start = schemas::parser_pos(parser);
                    let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
                        if stack.pop().is_some() {
                            self.close_and_mark(*slice_end);
                        }
                        if stack.is_empty() {
                            cursor = ComponentCursor::Outer;
                        }
                        continue;
                    };
                    let (abs_start, abs_end) = (
                        SourcePos(shift.0 + local_start.0),
                        SourcePos(shift.0 + schemas::parser_pos(parser).0),
                    );
                    if matches_top_close(&token, &stack) == Flag::Raised && stack.pop().is_some() {
                        self.close_and_mark(abs_end);
                        if stack.is_empty() {
                            cursor = ComponentCursor::Outer;
                        }
                        continue;
                    }
                    match schemas::component_step(&token) {
                        ComponentStep::Trivia => {}
                        step @ (ComponentStep::Function | ComponentStep::SimpleBlock) => {
                            self.open_component_block(step, &token, abs_start, abs_end);
                            stack.push(opening_block_close(&token));
                            *shift = abs_end;
                            let next_slice = match self.source.0.get(shift.0..slice_end.0) {
                                Some(sub) => sub,
                                None => EMPTY_SUFFIX,
                            };
                            *parser = schemas::make_parser(next_slice);
                        }
                        step @ (ComponentStep::Broken | ComponentStep::Content) => {
                            self.record_component_token(step, abs_start, abs_end);
                        }
                    }
                }
            }
        }
    }

    /// Locate the start of the `@keyword` token immediately preceding `at`.
    fn at_keyword_start(&self, at: SourcePos) -> SourcePos {
        let from = self.cursor.min(at);
        let Some(slice) = self.source.0.get(from.0..at.0) else {
            return from;
        };
        let mut scan = schemas::make_parser(slice);
        let mut last_start = from;
        loop {
            let pos = SourcePos(from.0 + schemas::parser_pos(&scan).0);
            if scan.next_including_whitespace_and_comments().is_err() {
                return last_start;
            }
            last_start = pos;
        }
    }

    /// Check whether `input` contains any non-trivia token and return its start position.
    fn first_non_trivia_pos(input: &mut Parser<'_>) -> FirstNonTrivia {
        let saved = input.state();
        loop {
            let pos = schemas::parser_pos(input);
            match input.next_including_whitespace_and_comments() {
                Ok(Token::WhiteSpace(_) | Token::Comment(_)) => {}
                Ok(_) => {
                    input.reset(&saved);
                    return FirstNonTrivia::At(pos);
                }
                Err(_) => {
                    input.reset(&saved);
                    return FirstNonTrivia::Exhausted;
                }
            }
        }
    }
}
