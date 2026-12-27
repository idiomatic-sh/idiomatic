//! Single-pass `cssparser` stylesheet parsing helpers operating on reusable `CssStorage`.

use super::super::constants::{SOFT_CAP_NODES, SOFT_CAP_TEXT_BYTES};
use super::super::schemas;
use super::super::types::{
    AtRuleBody, ComponentStep, CssNode, CssNodeRecord, CssSlice, CssSource, CssStorage,
    DecodedRange, NodeLink, OpenClosing, OpenFrame, SourceLen, SourcePos, StackDepth, TextBytePos,
};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use cssparser::{ParseError, Parser, Token};
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use ryo_language::{ByteSpan, FieldCode, Offset};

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

impl ParseArena<'_> {
    /// Initialize the root `Stylesheet` record.
    pub(in super::super) fn prepare_root(&mut self, full_len: SourceLen) {
        let root_span = ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(u32::try_from(full_len.0).unwrap_or(u32::MAX)),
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
        self.storage.open_stack.shrink_to(64);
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

    /// Record a decoded static name in `decoded_text` and return its byte range.
    pub(in super::super) fn intern_name(&mut self, name: CssSlice<'_>) -> DecodedRange {
        let start =
            TextBytePos(u32::try_from(self.storage.decoded_text.0.len()).unwrap_or(u32::MAX));
        self.storage.decoded_text.0.push_str(name.0);
        let end = TextBytePos(u32::try_from(self.storage.decoded_text.0.len()).unwrap_or(u32::MAX));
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
        let node = CssNode(u32::try_from(self.storage.nodes.len()).unwrap_or(u32::MAX));
        let parent_node = self.storage.open_stack.last().map(|frame| frame.node);
        let prev_sibling = parent_node
            .and_then(|parent| {
                self.storage
                    .nodes
                    .get(usize::try_from(parent.0).unwrap_or(usize::MAX))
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
            && let Some(prev_rec) = self
                .storage
                .nodes
                .get_mut(usize::try_from(prev.0).unwrap_or(usize::MAX))
        {
            prev_rec.next_sibling = NodeLink::Node(node);
        }
        if let Some(parent) = parent_node
            && let Some(parent_rec) = self
                .storage
                .nodes
                .get_mut(usize::try_from(parent.0).unwrap_or(usize::MAX))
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
                .get_mut(usize::try_from(frame.node.0).unwrap_or(usize::MAX))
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

    /// Default field assigned to component children of the open node.
    fn default_child_field(&self) -> FieldCode {
        match self.storage.open_stack.last().map(|frame| frame.kind) {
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
        }
    }

    /// Advance the high-water source cursor without tokenizing.
    #[inline]
    pub(in super::super) fn advance_cursor(&mut self, to: SourcePos) {
        if to > self.cursor {
            self.cursor = to;
        }
    }

    /// Walk component values inside a prelude, declaration value, function, or simple block.
    pub(in super::super) fn walk_components(&mut self, input: &mut Parser<'_>) {
        loop {
            let start = schemas::parser_pos(input);
            let Ok(token) = input.next_including_whitespace_and_comments().cloned() else {
                break;
            };
            let end = schemas::parser_pos(input);
            match schemas::component_step(&token) {
                ComponentStep::Trivia => {}
                ComponentStep::Function => {
                    let fn_name = if let Token::Function(name) = &token {
                        self.intern_name(CssSlice(name.as_ref()))
                    } else {
                        DecodedRange::Absent
                    };
                    let field = self.default_child_field();
                    self.open_node(
                        Node::Function,
                        field,
                        start,
                        NodeOperator::Absent,
                        fn_name,
                        OpenClosing::AtCursor,
                    );
                    self.advance_cursor(end);
                    self.walk_nested_component_block(input, start);
                }
                ComponentStep::SimpleBlock => {
                    let open_kind = schemas::token_kind(&token);
                    let open_span = ByteSpan {
                        start: schemas::file_offset(self.bom, start),
                        end: schemas::file_offset(self.bom, end),
                    };
                    let field = self.default_child_field();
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
                    self.advance_cursor(end);
                    self.walk_nested_component_block(input, start);
                }
                ComponentStep::Broken => {
                    self.record_diagnostic(start, end);
                    self.content_end = end;
                }
                ComponentStep::Content => {
                    self.content_end = end;
                }
            }
        }
    }

    /// Enter a `cssparser` nested block (depth-capped by `cssparser::Parser`) and close its node.
    fn walk_nested_component_block(&mut self, input: &mut Parser<'_>, start: SourcePos) {
        let nested: Result<(), ParseError<()>> = input.parse_nested_block(|inner| {
            self.walk_components(inner);
            Ok(())
        });
        let after = schemas::parser_pos(input);
        if nested.is_err() {
            self.record_diagnostic(start, after);
        }
        self.close_node(after);
        self.content_end = after;
    }

    /// Locate the start of the `@keyword` token immediately preceding `at`.
    fn at_keyword_start(&self, at: SourcePos) -> SourcePos {
        let from = self.cursor.min(at);
        let slice = self.source.0.get(from.0..at.0).unwrap_or_default();
        let mut scan = Parser::new(slice);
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
