//! Pure-Rust strictly iterative O(1)-stack YAML 1.2 parser implementing `ryo_parser::ParserServicePort`.

use crate::constants::{BYTES_PER_NODE_ESTIMATE, MIN_NODE_CAP};
use crate::parser_eof::{self, token_starts_node};
use crate::parser_leaves::{self, YamlNodePosition};
use crate::scanner::{YamlNextToken, YamlScanner};
use crate::scanner_chars::YamlMatch;
use crate::types::{
    YamlBlockScalarInfo, YamlDirectivePresence, YamlField, YamlFlowSep, YamlLexToken,
    YamlNodeFlagEntry, YamlNodeFlags, YamlNodeKind, YamlOptionalNode, YamlParseFrame,
    YamlScanToken, YamlScanTokenKind, YamlStorage, YamlTokenOrigin, YamlTokenPresence,
};
use ryo_parser::{
    BufferCapacity, FlatTreeBuilder, NodeIndex, OpenNodeHandle, ParseError, SourceOffset,
    SourceSpan, checked_offset,
};

/// Optional peeked token without bare `Option`.
#[derive(Clone, Copy, Debug)]
enum YamlPeekSlot {
    /// No token buffered in lookahead.
    Empty,
    /// One lookahead token buffered.
    Ready(YamlScanToken),
}

/// Strictly iterative O(1)-stack YAML 1.2 parser writing directly into [`FlatTreeBuilder`].
pub(crate) struct YamlFlatParser<'src, 'buf> {
    /// Borrowed UTF-8 YAML source text.
    pub(crate) source: &'src str,
    /// Validated total UTF-8 source byte length.
    pub(crate) source_len: SourceOffset,
    /// Streaming YAML 1.2 scanner.
    pub(crate) scanner: YamlScanner<'src, 'buf>,
    /// One-token lookahead buffer.
    peeked: YamlPeekSlot,
    /// Reusable explicit iterative continuation stack (zero recursion).
    pub(crate) frames: &'buf mut Vec<YamlParseFrame>,
    /// Target flat preorder AST node builder.
    pub(crate) builder: &'buf mut FlatTreeBuilder<YamlNodeKind, YamlField>,
    /// Sparse sorted per-node scalar/document auxiliary flags buffer (`Plain` omitted).
    pub(crate) node_flags: &'buf mut Vec<YamlNodeFlagEntry>,
    /// Dense 1-bit-per-node auxiliary flag bitset (`Plain` clear, non-`Plain` set).
    pub(crate) node_flag_bits: &'buf mut Vec<u64>,
    /// Target sorted block-scalar metadata buffer.
    pub(crate) block_scalars: &'buf mut Vec<YamlBlockScalarInfo>,
    /// Exact bitset of lexical tokens observed during parsing.
    pub(crate) present_tokens: &'buf mut YamlTokenPresence,
}

impl YamlFlatParser<'_, '_> {
    /// Build a `ParseError::Syntax` at valid UTF-8 byte span `(start, end)`.
    #[inline]
    pub(crate) fn syntax_err(start: SourceOffset, end: SourceOffset) -> ParseError {
        ParseError::Syntax {
            start: u32::from(start),
            end: u32::from(end),
            message: "invalid YAML 1.2 syntax",
        }
    }

    /// Peek the next token without consuming it.
    #[inline]
    pub(crate) fn peek(&mut self) -> Result<YamlScanToken, ParseError> {
        if let YamlPeekSlot::Ready(tok) = self.peeked {
            return Ok(tok);
        }
        let tok = self.read_scanner_token()?;
        self.peeked = YamlPeekSlot::Ready(tok);
        Ok(tok)
    }

    /// Consume and discard the next token.
    #[inline]
    pub(crate) fn eat_tok(&mut self) -> Result<(), ParseError> {
        let YamlScanToken { .. } = self.next_tok()?;
        Ok(())
    }

    /// Consume and return the next token.
    #[inline]
    pub(crate) fn next_tok(&mut self) -> Result<YamlScanToken, ParseError> {
        if let YamlPeekSlot::Ready(tok) = self.peeked {
            self.peeked = YamlPeekSlot::Empty;
            return Ok(tok);
        }
        self.read_scanner_token()
    }

    /// Poll one raw token from `self.scanner`.
    #[inline]
    fn read_scanner_token(&mut self) -> Result<YamlScanToken, ParseError> {
        match self.scanner.next_token().map_err(ParseError::from)? {
            YamlNextToken::Token(tok) => Ok(tok),
            YamlNextToken::Done => Err(Self::syntax_err(self.source_len, self.source_len)),
        }
    }

    /// Record that `token` appeared in this YAML stream.
    #[inline]
    pub(crate) fn mark_token(&mut self, token: YamlLexToken) {
        self.present_tokens.mark(token);
    }

    /// Record a non-`Plain` auxiliary flag bit for `index` in the dense O(1) bitset.
    #[inline]
    pub(crate) fn mark_node_flag_bit(&mut self, index: NodeIndex) -> Result<(), ParseError> {
        crate::storage::set_node_flag_bit(self.node_flag_bits, index)
    }

    /// Execute one iterative [`YamlParseFrame`] step on the explicit continuation stack.
    fn step_frame(&mut self, frame: YamlParseFrame) -> Result<(), ParseError> {
        match frame {
            YamlParseFrame::Stream { stream_handle } => self.step_stream(stream_handle),
            YamlParseFrame::DocumentHead {
                doc_handle,
                flag_slot,
                head_start,
                head_end,
                directives,
            } => parser_leaves::step_document_head(
                self, doc_handle, flag_slot, head_start, head_end, directives,
            ),
            YamlParseFrame::DocumentAfterBody {
                doc_handle,
                flag_slot,
                body_idx,
                doc_end,
                start_mark,
            } => {
                let body_span = self.builder.node_span(body_idx)?;
                parser_leaves::finish_document(
                    self,
                    doc_handle,
                    flag_slot,
                    doc_end.max(body_span.end),
                    start_mark,
                )
            }
            YamlParseFrame::CloseValue {
                wrap_handle,
                content_idx,
                props,
                prop_end,
            } => parser_leaves::step_close_value(self, wrap_handle, content_idx, props, prop_end),
            YamlParseFrame::CloseSeqItem {
                item_handle,
                child_idx,
            } => parser_leaves::step_close_seq_item(self, item_handle, child_idx),
            YamlParseFrame::BlockSequence {
                seq_handle,
                start_pos,
                first_child,
                last_child,
            } => self.step_block_sequence(seq_handle, start_pos, first_child, last_child),
            YamlParseFrame::IndentlessSequence {
                seq_handle,
                start_pos,
                first_child,
                last_child,
            } => self.step_indentless_sequence(seq_handle, start_pos, first_child, last_child),
            YamlParseFrame::BlockMapping {
                map_handle,
                start_pos,
                first_child,
                last_child,
            } => self.step_block_mapping(map_handle, start_pos, first_child, last_child),
            YamlParseFrame::FlowSequence { seq_handle, sep } => {
                self.step_flow_sequence(seq_handle, sep)
            }
            YamlParseFrame::FlowMapping {
                map_handle,
                start_pos,
                first_child,
                last_child,
                sep,
            } => self.step_flow_mapping(map_handle, start_pos, first_child, last_child, sep),
            YamlParseFrame::ExpectFlowMappingEnd => {
                let tok = self.peek()?;
                if tok.kind == YamlScanTokenKind::FlowMappingEnd {
                    self.eat_tok()
                } else {
                    Err(Self::syntax_err(tok.start, tok.end))
                }
            }
            YamlParseFrame::PairAfterKey {
                pair_handle,
                key_node_idx,
                key_tok_start,
                origin,
            } => parser_leaves::step_pair_after_key(
                self,
                pair_handle,
                key_node_idx,
                key_tok_start,
                origin,
            ),
            YamlParseFrame::PairAfterValue {
                pair_handle,
                val_node_idx,
            } => parser_leaves::step_pair_after_value(self, pair_handle, val_node_idx),
        }
    }

    /// Advance the top-level `Stream` frame by starting the next document or finishing at `StreamEnd`.
    fn step_stream(&mut self, stream_handle: OpenNodeHandle) -> Result<(), ParseError> {
        let peek = self.peek()?;
        if peek.kind == YamlScanTokenKind::StreamEnd {
            self.eat_tok()?;
            let closed = self.builder.close_node(stream_handle, self.source_len)?;
            debug_assert_eq!(closed, NodeIndex::ROOT, "stream root must close index 0");
            return Ok(());
        }
        let doc_handle =
            self.builder
                .open_node(YamlNodeKind::Document, YamlField::None, peek.start)?;
        let flag_slot = self.node_flags.len();
        self.node_flags.push(YamlNodeFlagEntry {
            node_index: doc_handle.index(),
            flags: YamlNodeFlags::Plain,
        });
        self.frames.push(YamlParseFrame::Stream { stream_handle });
        self.frames.push(YamlParseFrame::DocumentHead {
            doc_handle,
            flag_slot,
            head_start: peek.start,
            head_end: peek.start,
            directives: YamlDirectivePresence::Empty,
        });
        Ok(())
    }

    /// Advance a `BlockSequence` frame by consuming the next `BlockEntry` or closing at `BlockEnd`.
    fn step_block_sequence(
        &mut self,
        seq_handle: OpenNodeHandle,
        start_pos: SourceOffset,
        first_child: YamlOptionalNode,
        last_child: YamlOptionalNode,
    ) -> Result<(), ParseError> {
        let tok = self.peek()?;
        if tok.kind == YamlScanTokenKind::BlockEnd {
            self.eat_tok()?;
            return self.close_container(seq_handle, start_pos, first_child, last_child);
        }
        if tok.kind != YamlScanTokenKind::BlockEntry {
            return Err(Self::syntax_err(tok.start, tok.end));
        }
        let entry_tok = self.next_tok()?;
        self.mark_token(YamlLexToken::Dash);
        let next = self.peek()?;
        if token_starts_node(next.kind) == YamlMatch::Matched {
            let item_handle = self.builder.open_node(
                YamlNodeKind::BlockSequenceItem,
                YamlField::None,
                entry_tok.start,
            )?;
            self.builder
                .update_open_span(item_handle, SourceSpan::new(entry_tok.start, entry_tok.end))?;
            let item_idx = item_handle.index();
            let next_first = match first_child {
                YamlOptionalNode::Absent => YamlOptionalNode::At(item_idx),
                YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
            };
            self.frames.push(YamlParseFrame::BlockSequence {
                seq_handle,
                start_pos,
                first_child: next_first,
                last_child: YamlOptionalNode::At(item_idx),
            });
            let child_idx = self.builder.next_index()?;
            self.frames.push(YamlParseFrame::CloseSeqItem {
                item_handle,
                child_idx,
            });
            return parser_leaves::start_node(self, YamlField::None, YamlNodePosition::Ordinary);
        }
        let item_idx = self.builder.push_leaf(
            YamlNodeKind::BlockSequenceItem,
            YamlField::None,
            SourceSpan::new(entry_tok.start, entry_tok.end),
        )?;
        let next_first = match first_child {
            YamlOptionalNode::Absent => YamlOptionalNode::At(item_idx),
            YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
        };
        self.frames.push(YamlParseFrame::BlockSequence {
            seq_handle,
            start_pos,
            first_child: next_first,
            last_child: YamlOptionalNode::At(item_idx),
        });
        Ok(())
    }

    /// Advance an `IndentlessSequence` frame while `BlockEntry` tokens continue.
    fn step_indentless_sequence(
        &mut self,
        seq_handle: OpenNodeHandle,
        start_pos: SourceOffset,
        first_child: YamlOptionalNode,
        last_child: YamlOptionalNode,
    ) -> Result<(), ParseError> {
        let tok = self.peek()?;
        if tok.kind != YamlScanTokenKind::BlockEntry {
            return self.close_container(seq_handle, start_pos, first_child, last_child);
        }
        let entry_tok = self.next_tok()?;
        self.mark_token(YamlLexToken::Dash);
        let next = self.peek()?;
        if token_starts_node(next.kind) == YamlMatch::Matched {
            let item_handle = self.builder.open_node(
                YamlNodeKind::BlockSequenceItem,
                YamlField::None,
                entry_tok.start,
            )?;
            self.builder
                .update_open_span(item_handle, SourceSpan::new(entry_tok.start, entry_tok.end))?;
            let item_idx = item_handle.index();
            let next_first = match first_child {
                YamlOptionalNode::Absent => YamlOptionalNode::At(item_idx),
                YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
            };
            self.frames.push(YamlParseFrame::IndentlessSequence {
                seq_handle,
                start_pos,
                first_child: next_first,
                last_child: YamlOptionalNode::At(item_idx),
            });
            let child_idx = self.builder.next_index()?;
            self.frames.push(YamlParseFrame::CloseSeqItem {
                item_handle,
                child_idx,
            });
            return parser_leaves::start_node(self, YamlField::None, YamlNodePosition::Ordinary);
        }
        let item_idx = self.builder.push_leaf(
            YamlNodeKind::BlockSequenceItem,
            YamlField::None,
            SourceSpan::new(entry_tok.start, entry_tok.end),
        )?;
        let next_first = match first_child {
            YamlOptionalNode::Absent => YamlOptionalNode::At(item_idx),
            YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
        };
        self.frames.push(YamlParseFrame::IndentlessSequence {
            seq_handle,
            start_pos,
            first_child: next_first,
            last_child: YamlOptionalNode::At(item_idx),
        });
        Ok(())
    }

    /// Advance a `BlockMapping` frame by consuming the next pair or closing at `BlockEnd`.
    fn step_block_mapping(
        &mut self,
        map_handle: OpenNodeHandle,
        start_pos: SourceOffset,
        first_child: YamlOptionalNode,
        last_child: YamlOptionalNode,
    ) -> Result<(), ParseError> {
        let tok = self.peek()?;
        if tok.kind == YamlScanTokenKind::BlockEnd {
            self.eat_tok()?;
            return self.close_container(map_handle, start_pos, first_child, last_child);
        }
        if matches!(tok.kind, YamlScanTokenKind::Key | YamlScanTokenKind::Value) {
            let pair_idx = self.builder.next_index()?;
            let next_first = match first_child {
                YamlOptionalNode::Absent => YamlOptionalNode::At(pair_idx),
                YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
            };
            self.frames.push(YamlParseFrame::BlockMapping {
                map_handle,
                start_pos,
                first_child: next_first,
                last_child: YamlOptionalNode::At(pair_idx),
            });
            return parser_leaves::start_pair(self, YamlNodeKind::BlockMappingPair);
        }
        Err(Self::syntax_err(tok.start, tok.end))
    }

    /// Advance a `FlowSequence` frame by handling separators, items, implicit/explicit pairs, or `]`.
    fn step_flow_sequence(
        &mut self,
        seq_handle: OpenNodeHandle,
        sep: YamlFlowSep,
    ) -> Result<(), ParseError> {
        let mut tok = self.peek()?;
        if sep == YamlFlowSep::NeedCommaOrEnd {
            if tok.kind == YamlScanTokenKind::FlowEntry {
                self.eat_tok()?;
                self.mark_token(YamlLexToken::Comma);
                tok = self.peek()?;
            } else if tok.kind != YamlScanTokenKind::FlowSequenceEnd {
                return Err(Self::syntax_err(tok.start, tok.end));
            } else {
                // Closing `]` directly after last item without trailing comma.
            }
        }
        if tok.kind == YamlScanTokenKind::FlowSequenceEnd {
            let end_tok = self.next_tok()?;
            self.mark_token(YamlLexToken::RBracket);
            let closed = self.builder.close_node(seq_handle, end_tok.end)?;
            debug_assert_eq!(
                closed,
                seq_handle.index(),
                "closed flow sequence must match"
            );
            return Ok(());
        }
        self.frames.push(YamlParseFrame::FlowSequence {
            seq_handle,
            sep: YamlFlowSep::NeedCommaOrEnd,
        });
        if tok.kind == YamlScanTokenKind::Key {
            return parser_leaves::start_pair(self, YamlNodeKind::FlowPair);
        }
        if tok.kind == YamlScanTokenKind::FlowMappingStart
            && tok.origin == YamlTokenOrigin::Synthesized
        {
            self.eat_tok()?;
            self.frames.push(YamlParseFrame::ExpectFlowMappingEnd);
            return parser_leaves::start_pair(self, YamlNodeKind::FlowPair);
        }
        parser_leaves::start_node(self, YamlField::None, YamlNodePosition::Ordinary)
    }

    /// Advance a `FlowMapping` frame by handling separators, pairs, lone nodes (`{a}`), or `}`.
    fn step_flow_mapping(
        &mut self,
        map_handle: OpenNodeHandle,
        start_pos: SourceOffset,
        first_child: YamlOptionalNode,
        last_child: YamlOptionalNode,
        sep: YamlFlowSep,
    ) -> Result<(), ParseError> {
        let mut tok = self.peek()?;
        if sep == YamlFlowSep::NeedCommaOrEnd {
            if tok.kind == YamlScanTokenKind::FlowEntry {
                self.eat_tok()?;
                self.mark_token(YamlLexToken::Comma);
                tok = self.peek()?;
            } else if tok.kind != YamlScanTokenKind::FlowMappingEnd {
                return Err(Self::syntax_err(tok.start, tok.end));
            } else {
                // Closing `}` directly after last entry without trailing comma.
            }
        }
        if tok.kind == YamlScanTokenKind::FlowMappingEnd {
            let end_tok = self.next_tok()?;
            if end_tok.origin == YamlTokenOrigin::Synthesized {
                return self.close_container(map_handle, start_pos, first_child, last_child);
            }
            self.mark_token(YamlLexToken::RBrace);
            let closed = self.builder.close_node(map_handle, end_tok.end)?;
            debug_assert_eq!(closed, map_handle.index(), "closed flow mapping must match");
            return Ok(());
        }
        if matches!(tok.kind, YamlScanTokenKind::Key | YamlScanTokenKind::Value) {
            let child_idx = self.builder.next_index()?;
            let next_first = match first_child {
                YamlOptionalNode::Absent => YamlOptionalNode::At(child_idx),
                YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
            };
            self.frames.push(YamlParseFrame::FlowMapping {
                map_handle,
                start_pos,
                first_child: next_first,
                last_child: YamlOptionalNode::At(child_idx),
                sep: YamlFlowSep::NeedCommaOrEnd,
            });
            return parser_leaves::start_pair(self, YamlNodeKind::FlowPair);
        }
        if token_starts_node(tok.kind) == YamlMatch::Matched {
            let child_idx = self.builder.next_index()?;
            let next_first = match first_child {
                YamlOptionalNode::Absent => YamlOptionalNode::At(child_idx),
                YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
            };
            self.frames.push(YamlParseFrame::FlowMapping {
                map_handle,
                start_pos,
                first_child: next_first,
                last_child: YamlOptionalNode::At(child_idx),
                sep: YamlFlowSep::NeedCommaOrEnd,
            });
            return parser_leaves::start_node(self, YamlField::None, YamlNodePosition::Ordinary);
        }
        Err(Self::syntax_err(tok.start, tok.end))
    }

    /// Finalize a container span from its start offset and first/last emitted children.
    pub(crate) fn close_container(
        &mut self,
        handle: OpenNodeHandle,
        start_pos: SourceOffset,
        first_child: YamlOptionalNode,
        last_child: YamlOptionalNode,
    ) -> Result<(), ParseError> {
        let span_start = match first_child {
            YamlOptionalNode::At(first) => self.builder.node_span(first)?.start.min(start_pos),
            YamlOptionalNode::Absent => start_pos,
        };
        let span_end = match last_child {
            YamlOptionalNode::At(last) => self.builder.node_span(last)?.end.max(start_pos),
            YamlOptionalNode::Absent => start_pos,
        };
        let closed = self
            .builder
            .close_node_with_span(handle, SourceSpan::new(span_start, span_end))?;
        debug_assert_eq!(closed, handle.index(), "closed container handle must match");
        Ok(())
    }
}

/// Parse `source` directly into `storage` in one strictly iterative O(1)-stack pass.
pub(crate) fn parse_yaml_into(source: &str, storage: &mut YamlStorage) -> Result<(), ParseError> {
    let source_len = checked_offset(source.len())?;
    let estimated = (source.len() / BYTES_PER_NODE_ESTIMATE).max(MIN_NODE_CAP);
    storage
        .builder
        .reserve_nodes_exact(BufferCapacity::from(estimated));
    let stream_handle =
        storage
            .builder
            .open_node(YamlNodeKind::Stream, YamlField::None, SourceOffset::ZERO)?;

    let mut parser = YamlFlatParser {
        source,
        source_len,
        scanner: YamlScanner::new(source, &mut storage.scanner),
        peeked: YamlPeekSlot::Empty,
        frames: &mut storage.parse_frames,
        builder: &mut storage.builder,
        node_flags: &mut storage.node_flags,
        node_flag_bits: &mut storage.node_flag_bits,
        block_scalars: &mut storage.block_scalars,
        present_tokens: &mut storage.present_tokens,
    };

    let first = parser.next_tok()?;
    if first.kind != YamlScanTokenKind::StreamStart {
        return Err(YamlFlatParser::syntax_err(first.start, first.end));
    }
    parser.frames.push(YamlParseFrame::Stream { stream_handle });
    while let Some(frame) = parser.frames.pop() {
        parser.step_frame(frame)?;
    }

    if !storage.scanner.comment_spans.is_empty() {
        storage.present_tokens.mark(YamlLexToken::Comment);
    }
    if source.bytes().any(|byte| byte.is_ascii_whitespace()) {
        storage.present_tokens.mark(YamlLexToken::Whitespace);
    }
    storage.reset_parse_scratch();
    parser_eof::extend_eof_block_spans(source, &mut storage.builder, storage.node_flags.as_slice())
}
