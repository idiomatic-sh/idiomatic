//! Pure-Rust strictly iterative O(1)-stack YAML 1.2 frame driver and [`YamlArena`] lifecycle.

use crate::constants::{
    BYTES_PER_NODE_ESTIMATE, MIN_NODE_CAP, RETAIN_BLOCK_SCALAR_CAP, RETAIN_COMMENT_CAP,
    RETAIN_NODE_CAP, RETAIN_NODE_FLAG_BITS_CAP, RETAIN_NODE_FLAG_CAP, RETAIN_PARSE_FRAME_CAP,
    RETAIN_SCAN_STACK_CAP, RETAIN_SCAN_TOKEN_CAP,
};
use crate::parser_eof;
use crate::parser_leaves::{self, YamlNodePosition};
use crate::parser_state::{YamlFlatParser, YamlPeekSlot};
use crate::scanner::YamlScanner;
use crate::scanner_chars::YamlMatch;
use crate::syntax::{Field, LexToken, NodeFlagEntry, NodeFlags, NodeKind, TokenPresence};
use crate::types::{
    FlagSlot, NodeFlagBitWords, YamlArena, YamlDirectivePresence, YamlFlowSep, YamlOpenHandle,
    YamlOptionalNode, YamlParseFrame, YamlScanTokenKind, YamlScannerBuffers, YamlSource,
    YamlTokenOrigin, YamlTreeBuffer,
};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::{NODE_INDEX_ROOT, SOURCE_OFFSET_ZERO, SourceOffset};
use ryo_parser::tree::types::{BufferCapacity, BuilderCapacity, SourceSpan};
use std::collections::VecDeque;

/// Execute one iterative [`YamlParseFrame`] step on the explicit continuation stack.
pub(crate) fn step_frame(
    parser: &mut YamlFlatParser<'_, '_>,
    frame: YamlParseFrame,
) -> Result<(), ParseError> {
    match frame {
        YamlParseFrame::Stream { stream_handle } => step_stream(parser, stream_handle),
        YamlParseFrame::DocumentHead {
            doc_handle,
            flag_slot,
            head_start,
            head_end,
            directives,
        } => parser_leaves::step_document_head(
            parser, doc_handle, flag_slot, head_start, head_end, directives,
        ),
        YamlParseFrame::DocumentAfterBody {
            doc_handle,
            flag_slot,
            body_idx,
            doc_end,
            start_mark,
        } => {
            let body_span = parser.builder.node_span(body_idx)?;
            parser_leaves::finish_document(
                parser,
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
        } => parser_leaves::step_close_value(parser, wrap_handle, content_idx, props, prop_end),
        YamlParseFrame::CloseSeqItem {
            item_handle,
            child_idx,
        } => parser_leaves::step_close_seq_item(parser, item_handle, child_idx),
        YamlParseFrame::BlockSequence {
            seq_handle,
            start_pos,
            first_child,
            last_child,
        } => step_block_sequence(parser, seq_handle, start_pos, first_child, last_child),
        YamlParseFrame::IndentlessSequence {
            seq_handle,
            start_pos,
            first_child,
            last_child,
        } => step_indentless_sequence(parser, seq_handle, start_pos, first_child, last_child),
        YamlParseFrame::BlockMapping {
            map_handle,
            start_pos,
            first_child,
            last_child,
        } => step_block_mapping(parser, map_handle, start_pos, first_child, last_child),
        YamlParseFrame::FlowSequence { seq_handle, sep } => {
            step_flow_sequence(parser, seq_handle, sep)
        }
        YamlParseFrame::FlowMapping {
            map_handle,
            start_pos,
            first_child,
            last_child,
            sep,
        } => step_flow_mapping(parser, map_handle, start_pos, first_child, last_child, sep),
        YamlParseFrame::ExpectFlowMappingEnd => {
            let tok = parser.peek()?;
            if tok.kind == YamlScanTokenKind::FlowMappingEnd {
                parser.eat_tok()
            } else {
                Err(YamlFlatParser::syntax_err(tok.start, tok.end))
            }
        }
        YamlParseFrame::PairAfterKey {
            pair_handle,
            key_node_idx,
            key_tok_start,
            origin,
        } => parser_leaves::step_pair_after_key(
            parser,
            pair_handle,
            key_node_idx,
            key_tok_start,
            origin,
        ),
        YamlParseFrame::PairAfterValue {
            pair_handle,
            val_node_idx,
        } => parser_leaves::step_pair_after_value(parser, pair_handle, val_node_idx),
    }
}

/// Advance the top-level `Stream` frame by starting the next document or finishing at `StreamEnd`.
pub(crate) fn step_stream(
    parser: &mut YamlFlatParser<'_, '_>,
    stream_handle: YamlOpenHandle,
) -> Result<(), ParseError> {
    let peek = parser.peek()?;
    if peek.kind == YamlScanTokenKind::StreamEnd {
        parser.eat_tok()?;
        let closed = parser
            .builder
            .close_node(stream_handle, parser.source_len)?;
        debug_assert_eq!(closed, NODE_INDEX_ROOT, "stream root must close index 0");
        return Ok(());
    }
    let doc_handle = parser
        .builder
        .open_node(NodeKind::Document, Field::None, peek.start)?;
    let flag_slot = FlagSlot(parser.node_flags.len());
    parser.node_flags.push(NodeFlagEntry {
        node_index: doc_handle.index(),
        flags: NodeFlags::Plain,
    });
    parser.frames.push(YamlParseFrame::Stream { stream_handle });
    parser.frames.push(YamlParseFrame::DocumentHead {
        doc_handle,
        flag_slot,
        head_start: peek.start,
        head_end: peek.start,
        directives: YamlDirectivePresence::Empty,
    });
    Ok(())
}

/// Advance a `BlockSequence` frame by consuming the next `BlockEntry` or closing at `BlockEnd`.
pub(crate) fn step_block_sequence(
    parser: &mut YamlFlatParser<'_, '_>,
    seq_handle: YamlOpenHandle,
    start_pos: SourceOffset,
    first_child: YamlOptionalNode,
    last_child: YamlOptionalNode,
) -> Result<(), ParseError> {
    let tok = parser.peek()?;
    if tok.kind == YamlScanTokenKind::BlockEnd {
        parser.eat_tok()?;
        return parser.close_container(seq_handle, start_pos, first_child, last_child);
    }
    if tok.kind != YamlScanTokenKind::BlockEntry {
        return Err(YamlFlatParser::syntax_err(tok.start, tok.end));
    }
    let entry_tok = parser.next_tok()?;
    parser.mark_token(LexToken::Dash);
    let next = parser.peek()?;
    if parser_eof::token_starts_node(next.kind) == YamlMatch::Matched {
        let item_handle =
            parser
                .builder
                .open_node(NodeKind::BlockSequenceItem, Field::None, entry_tok.start)?;
        parser.builder.update_open_span(
            item_handle,
            SourceSpan { start: entry_tok.start, end: entry_tok.end },
        )?;
        let item_idx = item_handle.index();
        let next_first = match first_child {
            YamlOptionalNode::Absent => YamlOptionalNode::At(item_idx),
            YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
        };
        parser.frames.push(YamlParseFrame::BlockSequence {
            seq_handle,
            start_pos,
            first_child: next_first,
            last_child: YamlOptionalNode::At(item_idx),
        });
        let child_idx = parser.builder.next_index()?;
        parser.frames.push(YamlParseFrame::CloseSeqItem {
            item_handle,
            child_idx,
        });
        return parser_leaves::start_node(parser, Field::None, YamlNodePosition::Ordinary);
    }
    let item_idx = parser.builder.push_leaf(
        NodeKind::BlockSequenceItem,
        Field::None,
        SourceSpan { start: entry_tok.start, end: entry_tok.end },
    )?;
    let next_first = match first_child {
        YamlOptionalNode::Absent => YamlOptionalNode::At(item_idx),
        YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
    };
    parser.frames.push(YamlParseFrame::BlockSequence {
        seq_handle,
        start_pos,
        first_child: next_first,
        last_child: YamlOptionalNode::At(item_idx),
    });
    Ok(())
}

/// Advance an `IndentlessSequence` frame while `BlockEntry` tokens continue.
pub(crate) fn step_indentless_sequence(
    parser: &mut YamlFlatParser<'_, '_>,
    seq_handle: YamlOpenHandle,
    start_pos: SourceOffset,
    first_child: YamlOptionalNode,
    last_child: YamlOptionalNode,
) -> Result<(), ParseError> {
    let tok = parser.peek()?;
    if tok.kind != YamlScanTokenKind::BlockEntry {
        return parser.close_container(seq_handle, start_pos, first_child, last_child);
    }
    let entry_tok = parser.next_tok()?;
    parser.mark_token(LexToken::Dash);
    let next = parser.peek()?;
    if parser_eof::token_starts_node(next.kind) == YamlMatch::Matched {
        let item_handle =
            parser
                .builder
                .open_node(NodeKind::BlockSequenceItem, Field::None, entry_tok.start)?;
        parser.builder.update_open_span(
            item_handle,
            SourceSpan { start: entry_tok.start, end: entry_tok.end },
        )?;
        let item_idx = item_handle.index();
        let next_first = match first_child {
            YamlOptionalNode::Absent => YamlOptionalNode::At(item_idx),
            YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
        };
        parser.frames.push(YamlParseFrame::IndentlessSequence {
            seq_handle,
            start_pos,
            first_child: next_first,
            last_child: YamlOptionalNode::At(item_idx),
        });
        let child_idx = parser.builder.next_index()?;
        parser.frames.push(YamlParseFrame::CloseSeqItem {
            item_handle,
            child_idx,
        });
        return parser_leaves::start_node(parser, Field::None, YamlNodePosition::Ordinary);
    }
    let item_idx = parser.builder.push_leaf(
        NodeKind::BlockSequenceItem,
        Field::None,
        SourceSpan { start: entry_tok.start, end: entry_tok.end },
    )?;
    let next_first = match first_child {
        YamlOptionalNode::Absent => YamlOptionalNode::At(item_idx),
        YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
    };
    parser.frames.push(YamlParseFrame::IndentlessSequence {
        seq_handle,
        start_pos,
        first_child: next_first,
        last_child: YamlOptionalNode::At(item_idx),
    });
    Ok(())
}

/// Advance a `BlockMapping` frame by consuming the next pair or closing at `BlockEnd`.
pub(crate) fn step_block_mapping(
    parser: &mut YamlFlatParser<'_, '_>,
    map_handle: YamlOpenHandle,
    start_pos: SourceOffset,
    first_child: YamlOptionalNode,
    last_child: YamlOptionalNode,
) -> Result<(), ParseError> {
    let tok = parser.peek()?;
    if tok.kind == YamlScanTokenKind::BlockEnd {
        parser.eat_tok()?;
        return parser.close_container(map_handle, start_pos, first_child, last_child);
    }
    if matches!(tok.kind, YamlScanTokenKind::Key | YamlScanTokenKind::Value) {
        let pair_idx = parser.builder.next_index()?;
        let next_first = match first_child {
            YamlOptionalNode::Absent => YamlOptionalNode::At(pair_idx),
            YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
        };
        parser.frames.push(YamlParseFrame::BlockMapping {
            map_handle,
            start_pos,
            first_child: next_first,
            last_child: YamlOptionalNode::At(pair_idx),
        });
        return parser_leaves::start_pair(parser, NodeKind::BlockMappingPair);
    }
    Err(YamlFlatParser::syntax_err(tok.start, tok.end))
}

/// Advance a `FlowSequence` frame by handling separators, items, implicit/explicit pairs, or `]`.
pub(crate) fn step_flow_sequence(
    parser: &mut YamlFlatParser<'_, '_>,
    seq_handle: YamlOpenHandle,
    sep: YamlFlowSep,
) -> Result<(), ParseError> {
    let mut tok = parser.peek()?;
    if sep == YamlFlowSep::NeedCommaOrEnd {
        if tok.kind == YamlScanTokenKind::FlowEntry {
            parser.eat_tok()?;
            parser.mark_token(LexToken::Comma);
            tok = parser.peek()?;
        } else if tok.kind != YamlScanTokenKind::FlowSequenceEnd {
            return Err(YamlFlatParser::syntax_err(tok.start, tok.end));
        } else {
            // Closing `]` directly after last item without trailing comma.
        }
    }
    if tok.kind == YamlScanTokenKind::FlowSequenceEnd {
        let end_tok = parser.next_tok()?;
        parser.mark_token(LexToken::RBracket);
        let closed = parser.builder.close_node(seq_handle, end_tok.end)?;
        debug_assert_eq!(
            closed,
            seq_handle.index(),
            "closed flow sequence must match"
        );
        return Ok(());
    }
    parser.frames.push(YamlParseFrame::FlowSequence {
        seq_handle,
        sep: YamlFlowSep::NeedCommaOrEnd,
    });
    if tok.kind == YamlScanTokenKind::Key {
        return parser_leaves::start_pair(parser, NodeKind::FlowPair);
    }
    if tok.kind == YamlScanTokenKind::FlowMappingStart && tok.origin == YamlTokenOrigin::Synthesized
    {
        parser.eat_tok()?;
        parser.frames.push(YamlParseFrame::ExpectFlowMappingEnd);
        return parser_leaves::start_pair(parser, NodeKind::FlowPair);
    }
    parser_leaves::start_node(parser, Field::None, YamlNodePosition::Ordinary)
}

/// Advance a `FlowMapping` frame by handling separators, pairs, lone nodes (`{a}`), or `}`.
pub(crate) fn step_flow_mapping(
    parser: &mut YamlFlatParser<'_, '_>,
    map_handle: YamlOpenHandle,
    start_pos: SourceOffset,
    first_child: YamlOptionalNode,
    last_child: YamlOptionalNode,
    sep: YamlFlowSep,
) -> Result<(), ParseError> {
    let mut tok = parser.peek()?;
    if sep == YamlFlowSep::NeedCommaOrEnd {
        if tok.kind == YamlScanTokenKind::FlowEntry {
            parser.eat_tok()?;
            parser.mark_token(LexToken::Comma);
            tok = parser.peek()?;
        } else if tok.kind != YamlScanTokenKind::FlowMappingEnd {
            return Err(YamlFlatParser::syntax_err(tok.start, tok.end));
        } else {
            // Closing `}` directly after last entry without trailing comma.
        }
    }
    if tok.kind == YamlScanTokenKind::FlowMappingEnd {
        let end_tok = parser.next_tok()?;
        if end_tok.origin == YamlTokenOrigin::Synthesized {
            return parser.close_container(map_handle, start_pos, first_child, last_child);
        }
        parser.mark_token(LexToken::RBrace);
        let closed = parser.builder.close_node(map_handle, end_tok.end)?;
        debug_assert_eq!(closed, map_handle.index(), "closed flow mapping must match");
        return Ok(());
    }
    if matches!(tok.kind, YamlScanTokenKind::Key | YamlScanTokenKind::Value) {
        let child_idx = parser.builder.next_index()?;
        let next_first = match first_child {
            YamlOptionalNode::Absent => YamlOptionalNode::At(child_idx),
            YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
        };
        parser.frames.push(YamlParseFrame::FlowMapping {
            map_handle,
            start_pos,
            first_child: next_first,
            last_child: YamlOptionalNode::At(child_idx),
            sep: YamlFlowSep::NeedCommaOrEnd,
        });
        return parser_leaves::start_pair(parser, NodeKind::FlowPair);
    }
    if parser_eof::token_starts_node(tok.kind) == YamlMatch::Matched {
        let child_idx = parser.builder.next_index()?;
        let next_first = match first_child {
            YamlOptionalNode::Absent => YamlOptionalNode::At(child_idx),
            YamlOptionalNode::At(first) => YamlOptionalNode::At(first),
        };
        parser.frames.push(YamlParseFrame::FlowMapping {
            map_handle,
            start_pos,
            first_child: next_first,
            last_child: YamlOptionalNode::At(child_idx),
            sep: YamlFlowSep::NeedCommaOrEnd,
        });
        return parser_leaves::start_node(parser, Field::None, YamlNodePosition::Ordinary);
    }
    Err(YamlFlatParser::syntax_err(tok.start, tok.end))
}

impl YamlArena {
    /// Allocate empty reusable worker-local YAML arena with zero initial heap allocations.
    #[inline]
    pub(crate) fn empty() -> Self {
        Self {
            scanner: YamlScannerBuffers {
                tokens: VecDeque::new(),
                block_headers: Vec::new(),
                simple_keys: Vec::new(),
                active_simple_keys: Vec::new(),
                indents: Vec::new(),
                flow_states: Vec::new(),
                comment_spans: Vec::new(),
            },
            parse_frames: Vec::new(),
            builder: YamlTreeBuffer::empty(),
            node_flags: Vec::new(),
            node_flag_bits: NodeFlagBitWords(Vec::new()),
            block_scalars: Vec::new(),
            present_tokens: TokenPresence::EMPTY,
        }
    }

    /// Clear and cap all parse-only scratch buffers (scanner buffers and `parse_frames`) before lending `ParsedTree`.
    pub(crate) fn reset_parse_scratch(&mut self) {
        self.scanner.tokens.clear();
        if self.scanner.tokens.capacity() > RETAIN_SCAN_TOKEN_CAP {
            self.scanner.tokens.shrink_to(RETAIN_SCAN_TOKEN_CAP);
        }
        self.scanner.block_headers.clear();
        if self.scanner.block_headers.capacity() > RETAIN_BLOCK_SCALAR_CAP {
            self.scanner
                .block_headers
                .shrink_to(RETAIN_BLOCK_SCALAR_CAP);
        }
        self.scanner.simple_keys.clear();
        if self.scanner.simple_keys.capacity() > RETAIN_SCAN_STACK_CAP {
            self.scanner.simple_keys.shrink_to(RETAIN_SCAN_STACK_CAP);
        }
        self.scanner.active_simple_keys.clear();
        if self.scanner.active_simple_keys.capacity() > RETAIN_SCAN_STACK_CAP {
            self.scanner
                .active_simple_keys
                .shrink_to(RETAIN_SCAN_STACK_CAP);
        }
        self.scanner.indents.clear();
        if self.scanner.indents.capacity() > RETAIN_SCAN_STACK_CAP {
            self.scanner.indents.shrink_to(RETAIN_SCAN_STACK_CAP);
        }
        self.scanner.flow_states.clear();
        if self.scanner.flow_states.capacity() > RETAIN_SCAN_STACK_CAP {
            self.scanner.flow_states.shrink_to(RETAIN_SCAN_STACK_CAP);
        }
        self.parse_frames.clear();
        if self.parse_frames.capacity() > RETAIN_PARSE_FRAME_CAP {
            self.parse_frames.shrink_to(RETAIN_PARSE_FRAME_CAP);
        }
    }

    /// Clear all per-file state and shrink retained capacities back to bounded caps.
    pub(crate) fn reset_all(&mut self) {
        self.reset_parse_scratch();
        self.builder.reset(BuilderCapacity {
            nodes: BufferCapacity::from(RETAIN_NODE_CAP),
            frames: BufferCapacity::from(RETAIN_PARSE_FRAME_CAP),
        });
        self.node_flags.clear();
        if self.node_flags.capacity() > RETAIN_NODE_FLAG_CAP {
            self.node_flags.shrink_to(RETAIN_NODE_FLAG_CAP);
        }
        self.node_flag_bits.0.clear();
        if self.node_flag_bits.0.capacity() > RETAIN_NODE_FLAG_BITS_CAP {
            self.node_flag_bits.0.shrink_to(RETAIN_NODE_FLAG_BITS_CAP);
        }
        self.block_scalars.clear();
        if self.block_scalars.capacity() > RETAIN_BLOCK_SCALAR_CAP {
            self.block_scalars.shrink_to(RETAIN_BLOCK_SCALAR_CAP);
        }
        self.scanner.comment_spans.clear();
        if self.scanner.comment_spans.capacity() > RETAIN_COMMENT_CAP {
            self.scanner.comment_spans.shrink_to(RETAIN_COMMENT_CAP);
        }
        self.present_tokens = TokenPresence::EMPTY;
    }

    /// Total retained element capacity across primary reusable AST and parser buffers.
    pub(crate) fn retained_capacity(&self) -> BufferCapacity {
        let total = usize::from(self.builder.retained_capacity())
            .saturating_add(self.node_flags.capacity())
            .saturating_add(self.node_flag_bits.0.capacity())
            .saturating_add(self.block_scalars.capacity())
            .saturating_add(self.parse_frames.capacity())
            .saturating_add(self.scanner.tokens.capacity())
            .saturating_add(self.scanner.block_headers.capacity())
            .saturating_add(self.scanner.simple_keys.capacity())
            .saturating_add(self.scanner.active_simple_keys.capacity())
            .saturating_add(self.scanner.indents.capacity())
            .saturating_add(self.scanner.flow_states.capacity())
            .saturating_add(self.scanner.comment_spans.capacity());
        BufferCapacity::from(total)
    }

    /// Parse `source` directly into `self.builder` in one strictly iterative O(1)-stack pass.
    pub(crate) fn parse_into(&mut self, source: YamlSource<'_>) -> Result<(), ParseError> {
        let source_len = SourceOffset::try_from(source.0.len())?;
        let estimated = (source.0.len() / BYTES_PER_NODE_ESTIMATE).max(MIN_NODE_CAP);
        self.builder
            .reserve_nodes_exact(BufferCapacity::from(estimated));
        let stream_handle =
            self.builder
                .open_node(NodeKind::Stream, Field::None, SOURCE_OFFSET_ZERO)?;

        let mut parser = YamlFlatParser {
            source,
            source_len,
            scanner: YamlScanner::new(source, &mut self.scanner),
            peeked: YamlPeekSlot::Empty,
            frames: &mut self.parse_frames,
            builder: &mut self.builder,
            node_flags: &mut self.node_flags,
            node_flag_bits: &mut self.node_flag_bits,
            block_scalars: &mut self.block_scalars,
            present_tokens: &mut self.present_tokens,
        };

        let first = parser.next_tok()?;
        if first.kind != YamlScanTokenKind::StreamStart {
            return Err(YamlFlatParser::syntax_err(first.start, first.end));
        }
        parser.frames.push(YamlParseFrame::Stream { stream_handle });
        while let Some(frame) = parser.frames.pop() {
            step_frame(&mut parser, frame)?;
        }

        if !self.scanner.comment_spans.is_empty() {
            self.present_tokens.mark(LexToken::Comment);
        }
        if source.0.bytes().any(|byte| byte.is_ascii_whitespace()) {
            self.present_tokens.mark(LexToken::Whitespace);
        }
        self.reset_parse_scratch();
        parser_eof::extend_eof_block_spans(source, &mut self.builder, self.node_flags.as_slice())
    }
}
