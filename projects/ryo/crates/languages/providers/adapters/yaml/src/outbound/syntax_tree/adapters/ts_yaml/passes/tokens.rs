//! Zero-cache on-demand YAML lexical token queries (`direct_tokens`, `span_tokens`, `file_tokens`).

use super::super::constants::{DOC_END_MARKER, DOC_START_MARKER};
use super::super::schemas;
use super::super::types::{
    DocMarker, EntryIndex, TargetByte, TokenView, YamlBytePos, YamlBytes, YamlNode,
};
use super::token_bits::{self, TokenBits, TokenRange};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use ryo_parser::FlatNode;
use ryo_parser_yaml::{YamlCommentSpan, YamlField, YamlNodeFlagEntry, YamlNodeFlags, YamlNodeKind};

/// Zero-allocation on-demand token emitter writing directly into caller `out`.
struct DirectTokenSink<'a> {
    /// Source byte slice.
    bytes: YamlBytes<'a>,
    /// Flat preorder AST nodes.
    nodes: &'a [FlatNode<YamlNodeKind, YamlField>],
    /// Sparse sorted per-node scalar/document auxiliary flags.
    node_flags: &'a [YamlNodeFlagEntry],
    /// Sorted `#` comment spans captured during parsing.
    comments: &'a [YamlCommentSpan],
    /// Effective bitmask of requested tokens present in this file.
    filter: TokenBits,
    /// Half-open UTF-8 byte window tokens must lie within.
    range: TokenRange,
    /// Caller target token vector.
    out: &'a mut Vec<SyntaxToken>,
}

impl DirectTokenSink<'_> {
    /// Append one token if accepted by `self.filter` and contained in `self.range`.
    #[inline]
    fn push_tok(
        &mut self,
        start: YamlBytePos,
        end: YamlBytePos,
        token: Token,
        significance: TokenSignificance,
    ) {
        if self.filter.has_token(token) == Flag::Raised
            && self.range.encloses(start, end) == Flag::Raised
        {
            self.out.push(SyntaxToken {
                kind: syntax_types::kind_bits(Kind::Token(token)),
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(start.0),
                    end: Offset::from(end.0),
                },
                significance,
            });
        }
    }

    /// Sort newly appended tokens `self.out[out_start..]` in ascending `(span.start, span.end)` order.
    #[inline]
    fn finish_sorted(&mut self, out_start: EntryIndex) {
        if let Some(tail) = self.out.get_mut(out_start.0..)
            && tail.len() > 1_usize
        {
            tail.sort_unstable_by_key(|tok| (tok.span.start, tok.span.end));
        }
    }

    /// Emit all `#` comments contained in `[lo, hi)` using O(log C + k) binary search.
    fn emit_comments_in(&mut self, lo: YamlBytePos, hi: YamlBytePos) {
        if self.filter.has_token(Token::Comment) == Flag::Lowered || lo.0 >= hi.0 {
            return;
        }
        let first = self
            .comments
            .partition_point(|comment| u32::from(comment.end) <= lo.0);
        let Some(tail) = self.comments.get(first..) else {
            return;
        };
        let comment_kind = syntax_types::kind_bits(Kind::Token(Token::Comment));
        for &comment in tail {
            let start = YamlBytePos(u32::from(comment.start));
            let end = YamlBytePos(u32::from(comment.end));
            if start.0 >= hi.0 {
                break;
            }
            if start.0 >= lo.0 && end.0 <= hi.0 && self.range.encloses(start, end) == Flag::Raised {
                self.out.push(SyntaxToken {
                    kind: comment_kind,
                    field: FieldCode::NO_FIELD,
                    span: ByteSpan {
                        start: Offset::from(start.0),
                        end: Offset::from(end.0),
                    },
                    significance: TokenSignificance::Trivia,
                });
            }
        }
    }

    /// Emit `---` and `...` tokens directly owned by a `YamlNodeKind::Document`.
    fn collect_document_tokens(&mut self, doc: YamlNode, flat: FlatNode<YamlNodeKind, YamlField>) {
        let want_start = self.filter.has_token(Token::DocStart) == Flag::Raised;
        let want_end = self.filter.has_token(Token::DocEnd) == Flag::Raised;
        if !want_start && !want_end {
            return;
        }
        let flags = schemas::node_flags_at(self.node_flags, doc);
        let has_start = want_start
            && matches!(
                flags,
                YamlNodeFlags::DocHasStart | YamlNodeFlags::DocHasBoth
            );
        let has_end =
            want_end && matches!(flags, YamlNodeFlags::DocHasEnd | YamlNodeFlags::DocHasBoth);
        if !has_start && !has_end {
            return;
        }
        let flat_start = u32::from(flat.start());
        let flat_end = u32::from(flat.end());
        let subtree_end = u32::from(flat.subtree_end());
        let mut search_start = flat_start;
        let mut body_start = flat_end;
        let mut last_child_end = flat_start;
        let mut child = doc.0.saturating_add(1_u32);
        while child < subtree_end {
            let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            let child_start = u32::from(child_flat.start());
            let child_end = u32::from(child_flat.end());
            if matches!(
                child_flat.kind(),
                YamlNodeKind::YamlDirective
                    | YamlNodeKind::TagDirective
                    | YamlNodeKind::ReservedDirective
            ) {
                search_start = child_end;
            } else if body_start == flat_end {
                body_start = child_start;
            } else {
                // Additional child after body.
            }
            last_child_end = child_end;
            child = u32::from(child_flat.subtree_end());
        }
        if has_start
            && let FieldChild::Single(pos) = token_bits::find_marker_outside_comments(
                self.bytes,
                self.comments,
                YamlBytePos(search_start),
                YamlBytePos(body_start),
                DocMarker(DOC_START_MARKER),
            )
        {
            self.push_tok(
                pos,
                YamlBytePos(pos.0.saturating_add(3_u32)),
                Token::DocStart,
                TokenSignificance::Significant,
            );
        }
        if has_end
            && let FieldChild::Single(pos) = token_bits::find_marker_outside_comments(
                self.bytes,
                self.comments,
                YamlBytePos(last_child_end.max(flat_end.saturating_sub(3_u32))),
                YamlBytePos(flat_end),
                DocMarker(DOC_END_MARKER),
            )
        {
            self.push_tok(
                pos,
                YamlBytePos(pos.0.saturating_add(3_u32)),
                Token::DocEnd,
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit `{`/`}`, `[`/`]`, and `,` tokens directly owned by a flow mapping or flow sequence.
    fn collect_flow_collection_tokens(
        &mut self,
        node: YamlNode,
        flat: FlatNode<YamlNodeKind, YamlField>,
        open: Token,
        close: Token,
    ) {
        let want_open = self.filter.has_token(open) == Flag::Raised;
        let want_close = self.filter.has_token(close) == Flag::Raised;
        let want_comma = self.filter.has_token(Token::Comma) == Flag::Raised;
        if !want_open && !want_close && !want_comma {
            return;
        }
        let flat_start = u32::from(flat.start());
        let flat_end = u32::from(flat.end());
        if flat_end <= flat_start {
            return;
        }
        let open_end = flat_start.saturating_add(1_u32);
        if want_open {
            self.push_tok(
                YamlBytePos(flat_start),
                YamlBytePos(open_end),
                open,
                TokenSignificance::Significant,
            );
        }
        let close_start = flat_end.saturating_sub(1_u32);
        if want_close && close_start >= open_end {
            self.push_tok(
                YamlBytePos(close_start),
                YamlBytePos(flat_end),
                close,
                TokenSignificance::Significant,
            );
        }
        if !want_comma {
            return;
        }
        let mut cursor = open_end;
        let mut child = node.0.saturating_add(1_u32);
        let subtree_end = u32::from(flat.subtree_end());
        while child < subtree_end {
            let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            let child_start = u32::from(child_flat.start());
            let child_end = u32::from(child_flat.end());
            if child_start > cursor
                && cursor < self.range.end.0
                && child_start > self.range.start.0
                && let FieldChild::Single(comma_pos) = token_bits::find_byte_outside_comments(
                    self.bytes,
                    self.comments,
                    YamlBytePos(cursor),
                    YamlBytePos(child_start),
                    TargetByte(b','),
                )
            {
                let comma_end = YamlBytePos(comma_pos.0.saturating_add(1_u32));
                if self.range.encloses(comma_pos, comma_end) == Flag::Raised {
                    self.out.push(SyntaxToken {
                        kind: syntax_types::kind_bits(Kind::Token(Token::Comma)),
                        field: FieldCode::NO_FIELD,
                        span: ByteSpan {
                            start: Offset::from(comma_pos.0),
                            end: Offset::from(comma_end.0),
                        },
                        significance: TokenSignificance::Significant,
                    });
                }
            }
            cursor = cursor.max(child_end);
            if cursor >= self.range.end.0 {
                return;
            }
            child = u32::from(child_flat.subtree_end());
        }
        if cursor < close_start
            && cursor < self.range.end.0
            && close_start > self.range.start.0
            && let FieldChild::Single(comma_pos) = token_bits::find_byte_outside_comments(
                self.bytes,
                self.comments,
                YamlBytePos(cursor),
                YamlBytePos(close_start),
                TargetByte(b','),
            )
        {
            self.push_tok(
                comma_pos,
                YamlBytePos(comma_pos.0.saturating_add(1_u32)),
                Token::Comma,
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit `?` and `:` tokens directly owned by a `BlockMappingPair` or `FlowPair`.
    fn collect_pair_tokens(&mut self, pair: YamlNode, flat: FlatNode<YamlNodeKind, YamlField>) {
        let want_q = self.filter.has_token(Token::Question) == Flag::Raised;
        let want_colon = self.filter.has_token(Token::Colon) == Flag::Raised;
        if !want_q && !want_colon {
            return;
        }
        let key_child = schemas::pair_field_child(self.nodes, pair, YamlField::Key);
        let val_child = schemas::pair_field_child(self.nodes, pair, YamlField::Value);
        let key_span = match key_child {
            FieldChild::Single(node) => self.nodes.get(schemas::u32_to_usize(node.0)).copied(),
            FieldChild::Absent | FieldChild::Multiple => None,
        };
        let val_span = match val_child {
            FieldChild::Single(node) => self.nodes.get(schemas::u32_to_usize(node.0)).copied(),
            FieldChild::Absent | FieldChild::Multiple => None,
        };
        let flat_start = u32::from(flat.start());
        let flat_end = u32::from(flat.end());
        let mut colon_lo = flat_start;
        let start_byte = self.bytes.0.get(schemas::u32_to_usize(flat_start)).copied();
        if start_byte == Some(b'?')
            && key_span.is_none_or(|key| u32::from(key.start()) > flat_start)
        {
            if want_q {
                self.push_tok(
                    YamlBytePos(flat_start),
                    YamlBytePos(flat_start.saturating_add(1_u32)),
                    Token::Question,
                    TokenSignificance::Significant,
                );
            }
            colon_lo = flat_start.saturating_add(1_u32);
        }
        if !want_colon {
            return;
        }
        if let Some(key) = key_span {
            colon_lo = u32::from(key.end());
        }
        let colon_hi = match val_span {
            Some(val) => u32::from(val.start()),
            None => flat_end,
        };
        if colon_lo < colon_hi
            && let FieldChild::Single(colon_pos) = token_bits::find_byte_outside_comments(
                self.bytes,
                self.comments,
                YamlBytePos(colon_lo),
                YamlBytePos(colon_hi),
                TargetByte(b':'),
            )
        {
            self.push_tok(
                colon_pos,
                YamlBytePos(colon_pos.0.saturating_add(1_u32)),
                Token::Colon,
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit single-byte prefix or quote-pair tokens for leaf-like YAML constructs.
    fn collect_indicator_tokens(&mut self, flat: FlatNode<YamlNodeKind, YamlField>) {
        let flat_start = u32::from(flat.start());
        let flat_end = u32::from(flat.end());
        match flat.kind() {
            YamlNodeKind::BlockSequenceItem if flat_end > flat_start => {
                self.push_tok(
                    YamlBytePos(flat_start),
                    YamlBytePos(flat_start.saturating_add(1_u32)),
                    Token::Dash,
                    TokenSignificance::Significant,
                );
            }
            YamlNodeKind::BlockScalar if flat_end > flat_start => {
                let first = self.bytes.0.get(schemas::u32_to_usize(flat_start)).copied();
                let tok = if first == Some(b'>') {
                    Token::Greater
                } else {
                    Token::Pipe
                };
                self.push_tok(
                    YamlBytePos(flat_start),
                    YamlBytePos(flat_start.saturating_add(1_u32)),
                    tok,
                    TokenSignificance::Significant,
                );
            }
            YamlNodeKind::Anchor if flat_end > flat_start => {
                self.push_tok(
                    YamlBytePos(flat_start),
                    YamlBytePos(flat_start.saturating_add(1_u32)),
                    Token::Ampersand,
                    TokenSignificance::Significant,
                );
            }
            YamlNodeKind::Alias if flat_end > flat_start => {
                self.push_tok(
                    YamlBytePos(flat_start),
                    YamlBytePos(flat_start.saturating_add(1_u32)),
                    Token::Star,
                    TokenSignificance::Significant,
                );
            }
            YamlNodeKind::SingleQuoteScalar | YamlNodeKind::DoubleQuoteScalar
                if flat_end >= flat_start.saturating_add(2_u32) =>
            {
                let quote = if flat.kind() == YamlNodeKind::SingleQuoteScalar {
                    Token::SingleQuote
                } else {
                    Token::DoubleQuote
                };
                self.push_tok(
                    YamlBytePos(flat_start),
                    YamlBytePos(flat_start.saturating_add(1_u32)),
                    quote,
                    TokenSignificance::Significant,
                );
                self.push_tok(
                    YamlBytePos(flat_end.saturating_sub(1_u32)),
                    YamlBytePos(flat_end),
                    quote,
                    TokenSignificance::Significant,
                );
            }
            YamlNodeKind::Stream
            | YamlNodeKind::Document
            | YamlNodeKind::BlockValue
            | YamlNodeKind::FlowValue
            | YamlNodeKind::BlockMapping
            | YamlNodeKind::BlockMappingPair
            | YamlNodeKind::BlockSequence
            | YamlNodeKind::BlockSequenceItem
            | YamlNodeKind::BlockScalar
            | YamlNodeKind::FlowMapping
            | YamlNodeKind::FlowPair
            | YamlNodeKind::FlowSequence
            | YamlNodeKind::PlainScalar
            | YamlNodeKind::SingleQuoteScalar
            | YamlNodeKind::DoubleQuoteScalar
            | YamlNodeKind::BooleanScalar
            | YamlNodeKind::FloatScalar
            | YamlNodeKind::IntegerScalar
            | YamlNodeKind::NullScalar
            | YamlNodeKind::StringScalar
            | YamlNodeKind::EscapeSequence
            | YamlNodeKind::Alias
            | YamlNodeKind::AliasName
            | YamlNodeKind::Anchor
            | YamlNodeKind::AnchorName
            | YamlNodeKind::Tag
            | YamlNodeKind::YamlDirective
            | YamlNodeKind::YamlVersion
            | YamlNodeKind::TagDirective
            | YamlNodeKind::TagHandle
            | YamlNodeKind::TagPrefix
            | YamlNodeKind::ReservedDirective
            | YamlNodeKind::DirectiveName
            | YamlNodeKind::DirectiveParameter => {}
        }
    }

    /// Emit direct tokens contributed by flat node `node`.
    #[inline]
    fn collect_node_tokens(&mut self, node: YamlNode, flat: FlatNode<YamlNodeKind, YamlField>) {
        match flat.kind() {
            YamlNodeKind::Document => self.collect_document_tokens(node, flat),
            YamlNodeKind::FlowMapping => {
                self.collect_flow_collection_tokens(node, flat, Token::LBrace, Token::RBrace);
            }
            YamlNodeKind::FlowSequence => {
                self.collect_flow_collection_tokens(node, flat, Token::LBracket, Token::RBracket);
            }
            YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair => {
                self.collect_pair_tokens(node, flat);
            }
            YamlNodeKind::BlockSequenceItem
            | YamlNodeKind::BlockScalar
            | YamlNodeKind::Anchor
            | YamlNodeKind::Alias
            | YamlNodeKind::SingleQuoteScalar
            | YamlNodeKind::DoubleQuoteScalar => self.collect_indicator_tokens(flat),
            YamlNodeKind::Stream
            | YamlNodeKind::BlockValue
            | YamlNodeKind::FlowValue
            | YamlNodeKind::BlockMapping
            | YamlNodeKind::BlockSequence
            | YamlNodeKind::PlainScalar
            | YamlNodeKind::BooleanScalar
            | YamlNodeKind::FloatScalar
            | YamlNodeKind::IntegerScalar
            | YamlNodeKind::NullScalar
            | YamlNodeKind::StringScalar
            | YamlNodeKind::EscapeSequence
            | YamlNodeKind::AliasName
            | YamlNodeKind::AnchorName
            | YamlNodeKind::Tag
            | YamlNodeKind::YamlDirective
            | YamlNodeKind::YamlVersion
            | YamlNodeKind::TagDirective
            | YamlNodeKind::TagHandle
            | YamlNodeKind::TagPrefix
            | YamlNodeKind::ReservedDirective
            | YamlNodeKind::DirectiveName
            | YamlNodeKind::DirectiveParameter => {}
        }
    }
}

/// Collect direct lexical tokens owned by `node` (excluding tokens inside direct child AST nodes) with zero cache allocation.
pub(in super::super) fn direct_tokens(
    view: TokenView<'_>,
    node: YamlNode,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let filter =
        TokenBits::from_presence(view.present).intersect(TokenBits::from_selection(selection));
    if filter.is_empty() == Flag::Raised {
        return;
    }
    let Some(&flat) = view.nodes.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let start_local = u32::from(flat.start());
    let end_local = u32::from(flat.end());
    let subtree_end = u32::from(flat.subtree_end());
    let out_start = EntryIndex(out.len());
    let mut sink = DirectTokenSink {
        bytes: YamlBytes(view.source.0.as_bytes()),
        nodes: view.nodes,
        node_flags: view.node_flags,
        comments: view.comments,
        filter,
        range: TokenRange {
            start: YamlBytePos(start_local),
            end: YamlBytePos(end_local),
        },
        out,
    };
    if filter.intersects(TokenBits::SIGNIFICANT) == Flag::Raised {
        sink.collect_node_tokens(node, flat);
    }
    if filter.has_token(Token::Comment) == Flag::Raised && !view.comments.is_empty() {
        let mut cursor = start_local;
        let mut child = node.0.saturating_add(1_u32);
        while child < subtree_end {
            let Some(&child_flat) = view.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            let child_start = u32::from(child_flat.start());
            let child_end = u32::from(child_flat.end());
            if child_start > cursor {
                sink.emit_comments_in(YamlBytePos(cursor), YamlBytePos(child_start.min(end_local)));
            }
            cursor = cursor.max(child_end);
            child = u32::from(child_flat.subtree_end());
        }
        if cursor < end_local {
            sink.emit_comments_in(YamlBytePos(cursor), YamlBytePos(end_local));
        }
    }
    sink.finish_sorted(out_start);
}

/// Collect all tokens contained in `span` matching `selection` by skipping non-overlapping subtrees with zero cache allocation.
pub(in super::super) fn span_tokens(
    view: TokenView<'_>,
    node: YamlNode,
    span: ByteSpan,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    if span.start >= span.end {
        return;
    }
    let filter =
        TokenBits::from_presence(view.present).intersect(TokenBits::from_selection(selection));
    if filter.is_empty() == Flag::Raised {
        return;
    }
    let target_start = u32::from(span.start);
    let target_end = u32::from(span.end);
    let out_start = EntryIndex(out.len());
    let mut sink = DirectTokenSink {
        bytes: YamlBytes(view.source.0.as_bytes()),
        nodes: view.nodes,
        node_flags: view.node_flags,
        comments: view.comments,
        filter,
        range: TokenRange {
            start: YamlBytePos(target_start),
            end: YamlBytePos(target_end),
        },
        out,
    };
    if filter.intersects(TokenBits::SIGNIFICANT) == Flag::Raised {
        let (mut idx, limit) = match view.nodes.get(schemas::u32_to_usize(node.0)) {
            Some(&node_flat)
                if u32::from(node_flat.start()) <= target_start
                    && target_end <= u32::from(node_flat.end()) =>
            {
                (
                    schemas::u32_to_usize(node.0),
                    schemas::u32_to_usize(u32::from(node_flat.subtree_end())).min(view.nodes.len()),
                )
            }
            _ => (0_usize, view.nodes.len()),
        };
        while idx < limit {
            let Some(&flat) = view.nodes.get(idx) else {
                break;
            };
            let flat_start = u32::from(flat.start());
            let flat_end = u32::from(flat.end());
            if flat_end <= target_start || flat_start >= target_end {
                let next = schemas::u32_to_usize(u32::from(flat.subtree_end()));
                idx = if next > idx {
                    next
                } else {
                    idx.saturating_add(1_usize)
                };
                continue;
            }
            if let Ok(idx_u32) = u32::try_from(idx) {
                sink.collect_node_tokens(YamlNode(idx_u32), flat);
            }
            idx = idx.saturating_add(1_usize);
        }
    }
    sink.emit_comments_in(YamlBytePos(target_start), YamlBytePos(target_end));
    sink.finish_sorted(out_start);
}

/// Append all tokens in the file matching `selection` directly into `out` with zero retained cache.
pub(in super::super) fn file_tokens(
    view: TokenView<'_>,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let filter =
        TokenBits::from_presence(view.present).intersect(TokenBits::from_selection(selection));
    if filter.is_empty() == Flag::Raised {
        return;
    }
    let out_start = EntryIndex(out.len());
    let has_significant = filter.intersects(TokenBits::SIGNIFICANT) == Flag::Raised;
    let mut sink = DirectTokenSink {
        bytes: YamlBytes(view.source.0.as_bytes()),
        nodes: view.nodes,
        node_flags: view.node_flags,
        comments: view.comments,
        filter,
        range: TokenRange::FULL,
        out,
    };
    if has_significant {
        for (raw_idx, &flat) in view.nodes.iter().enumerate() {
            if let Ok(idx) = u32::try_from(raw_idx) {
                sink.collect_node_tokens(YamlNode(idx), flat);
            }
        }
    }
    if filter.has_token(Token::Comment) == Flag::Raised {
        let comment_kind = syntax_types::kind_bits(Kind::Token(Token::Comment));
        for &comment in view.comments {
            sink.out.push(SyntaxToken {
                kind: comment_kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(u32::from(comment.start)),
                    end: Offset::from(u32::from(comment.end)),
                },
                significance: TokenSignificance::Trivia,
            });
        }
    }
    if has_significant {
        sink.finish_sorted(out_start);
    }
}
