//! Core stateful driver [`YamlFlatParser`] owning lookahead, token helpers, and container closure.

use crate::constants::ERR_INVALID_YAML;
use crate::scanner::YamlScanner;
use crate::scanner_chars::YamlMatch;
use crate::scanner_dispatch;
use crate::syntax::{
    YamlBlockScalarInfo, YamlField, YamlLexToken, YamlNodeFlagEntry, YamlNodeKind,
    YamlTokenPresence,
};
use crate::types::{
    NodeFlagBitWords, TokenSeq, YamlOptionalNode, YamlParseFrame, YamlScanToken, YamlScanTokenKind,
    YamlSource, YamlStreamPhase,
};
use ryo_parser::{
    FlatTreeBuilder, NodeIndex, OpenNodeHandle, ParseError, SourceOffset, SourceSpan,
};

/// Optional peeked token without bare `Option`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum YamlPeekSlot {
    /// No token buffered in lookahead.
    Empty,
    /// One lookahead token buffered.
    Ready(YamlScanToken),
}

/// Strictly iterative O(1)-stack YAML 1.2 parser writing directly into [`FlatTreeBuilder`].
pub(crate) struct YamlFlatParser<'src, 'buf> {
    /// Borrowed UTF-8 YAML source text.
    pub(crate) source: YamlSource<'src>,
    /// Validated total UTF-8 source byte length.
    pub(crate) source_len: SourceOffset,
    /// Streaming YAML 1.2 scanner.
    pub(crate) scanner: YamlScanner<'src, 'buf>,
    /// One-token lookahead buffer.
    pub(crate) peeked: YamlPeekSlot,
    /// Reusable explicit iterative continuation stack (zero recursion).
    pub(crate) frames: &'buf mut Vec<YamlParseFrame>,
    /// Target flat preorder AST node builder.
    pub(crate) builder: &'buf mut FlatTreeBuilder<YamlNodeKind, YamlField>,
    /// Sparse sorted per-node scalar/document auxiliary flags buffer (`Plain` omitted).
    pub(crate) node_flags: &'buf mut Vec<YamlNodeFlagEntry>,
    /// Dense 1-bit-per-node auxiliary flag bitset (`Plain` clear, non-`Plain` set).
    pub(crate) node_flag_bits: &'buf mut NodeFlagBitWords,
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
            message: ERR_INVALID_YAML,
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
        if self.scanner.stream_phase == YamlStreamPhase::Finished {
            return Err(Self::syntax_err(self.source_len, self.source_len));
        }
        loop {
            let need_more = if self.scanner.buf.tokens.is_empty() {
                YamlMatch::Matched
            } else {
                self.scanner.stale_simple_keys().map_err(ParseError::from)?;
                self.scanner.has_blocking_simple_key()
            };
            if need_more == YamlMatch::Unmatched {
                break;
            }
            scanner_dispatch::fetch_next_token(&mut self.scanner).map_err(ParseError::from)?;
        }
        let Some(token) = self.scanner.buf.tokens.pop_front() else {
            return Err(ParseError::from(
                self.scanner.syntax_error(self.scanner.pos),
            ));
        };
        self.scanner.tokens_parsed = TokenSeq(self.scanner.tokens_parsed.0.saturating_add(1_usize));
        if token.kind == YamlScanTokenKind::StreamEnd {
            self.scanner.stream_phase = YamlStreamPhase::Finished;
        }
        Ok(token)
    }

    /// Record that `token` appeared in this YAML stream.
    #[inline]
    pub(crate) fn mark_token(&mut self, token: YamlLexToken) {
        self.present_tokens.mark(token);
    }

    /// Record a non-`Plain` auxiliary flag bit for `index` in the dense O(1) bitset.
    #[inline]
    pub(crate) fn mark_node_flag_bit(&mut self, index: NodeIndex) -> Result<(), ParseError> {
        let idx = ryo_parser::node_index_to_usize(index)?;
        let word_idx = idx >> 6_u32;
        let needed = word_idx.saturating_add(1_usize);
        if self.node_flag_bits.0.len() < needed {
            self.node_flag_bits.0.resize(needed, 0_u64);
        }
        if let Some(word) = self.node_flag_bits.0.get_mut(word_idx) {
            *word |= 1_u64 << (idx & 63_usize);
        }
        Ok(())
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
