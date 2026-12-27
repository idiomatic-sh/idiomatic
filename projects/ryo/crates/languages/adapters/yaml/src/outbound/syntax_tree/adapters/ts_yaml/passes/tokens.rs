//! Lazy YAML lexical token materialization, binary-searched token queries, and `#` comment projection.

use super::super::schemas;
use super::super::types::{
    CommentSpan, FlatField, FlatKind, FlatYamlNode, LazyYamlTokens, NodeFlags, ScannedYamlToken,
    SourceText, YamlNode,
};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, KindMask, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Cohesive lazy lexical token collector operating over flat AST nodes and comment spans.
struct TokenCollector<'a> {
    /// Post-BOM UTF-8 YAML source text.
    source: &'a str,
    /// Post-BOM source byte slice.
    bytes: &'a [u8],
    /// Flat preorder AST nodes.
    nodes: &'a [FlatYamlNode],
    /// Sorted `#` comment spans captured during parsing.
    comments: &'a [CommentSpan],
    /// Accumulated lexical tokens (sorted by start offset at completion).
    tokens: Vec<ScannedYamlToken>,
    /// Exact kind mask of all emitted tokens (and whitespace extra).
    mask: KindMask,
}

/// Find the byte offset of the first `target` byte in `bytes[lo..hi]` outside `comments`.
fn find_byte_outside_comments(
    bytes: &[u8],
    comments: &[CommentSpan],
    lo: u32,
    hi: u32,
    target: u8,
) -> FieldChild<u32> {
    let start = schemas::u32_to_usize(lo);
    let end = schemas::u32_to_usize(hi).min(bytes.len());
    let mut c_idx = comments.partition_point(|comment| comment.end <= lo);
    let mut skip_until = 0_usize;
    for pos in start..end {
        if pos < skip_until {
            continue;
        }
        if let Some(&comment) = comments.get(c_idx) {
            let c_start = schemas::u32_to_usize(comment.start);
            let c_end = schemas::u32_to_usize(comment.end);
            if pos >= c_start && pos < c_end {
                skip_until = c_end;
                c_idx = c_idx.saturating_add(1_usize);
                continue;
            }
        }
        if bytes.get(pos) == Some(&target) {
            return FieldChild::Single(schemas::usize_to_u32(pos));
        }
    }
    FieldChild::Absent
}

/// Find a 3-byte document marker (`---` or `...`) in `bytes[lo..hi]` outside `comments`.
fn find_marker_outside_comments(
    bytes: &[u8],
    comments: &[CommentSpan],
    lo: u32,
    hi: u32,
    marker: [u8; 3],
) -> FieldChild<u32> {
    let mut pos = schemas::u32_to_usize(lo);
    let end = schemas::u32_to_usize(hi).min(bytes.len());
    let mut c_idx = comments.partition_point(|comment| comment.end <= lo);
    while pos.saturating_add(3_usize) <= end {
        if let Some(&comment) = comments.get(c_idx) {
            let c_start = schemas::u32_to_usize(comment.start);
            let c_end = schemas::u32_to_usize(comment.end);
            if pos >= c_start && pos < c_end {
                pos = c_end;
                c_idx = c_idx.saturating_add(1_usize);
                continue;
            }
        }
        if bytes.get(pos..pos.saturating_add(3_usize)) == Some(marker.as_slice()) {
            return FieldChild::Single(schemas::usize_to_u32(pos));
        }
        pos = pos.saturating_add(1_usize);
    }
    FieldChild::Absent
}

impl TokenCollector<'_> {
    /// Append one significant lexical token and mark its kind in `self.mask`.
    #[inline]
    fn push_tok(&mut self, start: u32, end: u32, token: Token, significance: TokenSignificance) {
        let kind = syntax_types::kind_bits(Kind::Token(token));
        self.mask.extend([kind]);
        self.tokens.push(ScannedYamlToken {
            start,
            end,
            kind,
            significance,
        });
    }

    /// Emit `---` and `...` tokens directly owned by a `FlatKind::Document`.
    fn collect_document_tokens(&mut self, doc_idx: u32, flat: FlatYamlNode) {
        let has_start = matches!(flat.flags, NodeFlags::DocHasStart | NodeFlags::DocHasBoth);
        let has_end = matches!(flat.flags, NodeFlags::DocHasEnd | NodeFlags::DocHasBoth);
        if !has_start && !has_end {
            return;
        }
        let mut search_start = flat.start;
        let mut body_start = flat.end;
        let mut last_child_end = flat.start;
        let mut child = doc_idx.saturating_add(1_u32);
        while child < flat.subtree_end {
            let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            if matches!(
                child_flat.kind,
                FlatKind::YamlDirective | FlatKind::TagDirective | FlatKind::ReservedDirective
            ) {
                search_start = child_flat.end;
            } else if body_start == flat.end {
                body_start = child_flat.start;
            } else {
                // Additional child after body.
            }
            last_child_end = child_flat.end;
            child = child_flat.subtree_end;
        }
        if has_start
            && let FieldChild::Single(pos) = find_marker_outside_comments(
                self.bytes,
                self.comments,
                search_start,
                body_start,
                *b"---",
            )
        {
            self.push_tok(
                pos,
                pos.saturating_add(3_u32),
                Token::DocStart,
                TokenSignificance::Significant,
            );
        }
        if has_end
            && let FieldChild::Single(pos) = find_marker_outside_comments(
                self.bytes,
                self.comments,
                last_child_end.max(flat.end.saturating_sub(3_u32)),
                flat.end,
                *b"...",
            )
        {
            self.push_tok(
                pos,
                pos.saturating_add(3_u32),
                Token::DocEnd,
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit `{`/`}`, `[`/`]`, and `,` tokens directly owned by a flow mapping or flow sequence.
    fn collect_flow_collection_tokens(
        &mut self,
        node_idx: u32,
        flat: FlatYamlNode,
        open: Token,
        close: Token,
    ) {
        if flat.end <= flat.start {
            return;
        }
        let open_end = flat.start.saturating_add(1_u32);
        self.push_tok(flat.start, open_end, open, TokenSignificance::Significant);
        let close_start = flat.end.saturating_sub(1_u32);
        if close_start >= open_end {
            self.push_tok(close_start, flat.end, close, TokenSignificance::Significant);
        }
        let mut cursor = open_end;
        let mut child = node_idx.saturating_add(1_u32);
        while child < flat.subtree_end {
            let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            if child_flat.start > cursor
                && let FieldChild::Single(comma_pos) = find_byte_outside_comments(
                    self.bytes,
                    self.comments,
                    cursor,
                    child_flat.start,
                    b',',
                )
            {
                self.push_tok(
                    comma_pos,
                    comma_pos.saturating_add(1_u32),
                    Token::Comma,
                    TokenSignificance::Significant,
                );
            }
            cursor = cursor.max(child_flat.end);
            child = child_flat.subtree_end;
        }
        if cursor < close_start
            && let FieldChild::Single(comma_pos) =
                find_byte_outside_comments(self.bytes, self.comments, cursor, close_start, b',')
        {
            self.push_tok(
                comma_pos,
                comma_pos.saturating_add(1_u32),
                Token::Comma,
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit `?` and `:` tokens directly owned by a `BlockMappingPair` or `FlowPair`.
    fn collect_pair_tokens(&mut self, pair_idx: u32, flat: FlatYamlNode) {
        let key_child = schemas::pair_field_child(self.nodes, pair_idx, FlatField::Key);
        let val_child = schemas::pair_field_child(self.nodes, pair_idx, FlatField::Value);
        let key_span = match key_child {
            FieldChild::Single(node) => self.nodes.get(schemas::u32_to_usize(node.0)).copied(),
            FieldChild::Absent | FieldChild::Multiple => None,
        };
        let val_span = match val_child {
            FieldChild::Single(node) => self.nodes.get(schemas::u32_to_usize(node.0)).copied(),
            FieldChild::Absent | FieldChild::Multiple => None,
        };
        let mut colon_lo = flat.start;
        let start_byte = self.bytes.get(schemas::u32_to_usize(flat.start)).copied();
        if start_byte == Some(b'?') && key_span.is_none_or(|key| key.start > flat.start) {
            self.push_tok(
                flat.start,
                flat.start.saturating_add(1_u32),
                Token::Question,
                TokenSignificance::Significant,
            );
            colon_lo = flat.start.saturating_add(1_u32);
        }
        if let Some(key) = key_span {
            colon_lo = key.end;
        }
        let colon_hi = match val_span {
            Some(val) => val.start,
            None => flat.end,
        };
        if colon_lo < colon_hi
            && let FieldChild::Single(colon_pos) =
                find_byte_outside_comments(self.bytes, self.comments, colon_lo, colon_hi, b':')
        {
            self.push_tok(
                colon_pos,
                colon_pos.saturating_add(1_u32),
                Token::Colon,
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit single-byte prefix or quote-pair tokens for leaf-like YAML constructs.
    fn collect_indicator_tokens(&mut self, flat: FlatYamlNode) {
        match flat.kind {
            FlatKind::BlockSequenceItem if flat.end > flat.start => {
                self.push_tok(
                    flat.start,
                    flat.start.saturating_add(1_u32),
                    Token::Dash,
                    TokenSignificance::Significant,
                );
            }
            FlatKind::BlockScalar if flat.end > flat.start => {
                let first = self.bytes.get(schemas::u32_to_usize(flat.start)).copied();
                let tok = if first == Some(b'>') {
                    Token::Greater
                } else {
                    Token::Pipe
                };
                self.push_tok(
                    flat.start,
                    flat.start.saturating_add(1_u32),
                    tok,
                    TokenSignificance::Significant,
                );
            }
            FlatKind::Anchor if flat.end > flat.start => {
                self.push_tok(
                    flat.start,
                    flat.start.saturating_add(1_u32),
                    Token::Ampersand,
                    TokenSignificance::Significant,
                );
            }
            FlatKind::Alias if flat.end > flat.start => {
                self.push_tok(
                    flat.start,
                    flat.start.saturating_add(1_u32),
                    Token::Star,
                    TokenSignificance::Significant,
                );
            }
            FlatKind::SingleQuoteScalar | FlatKind::DoubleQuoteScalar
                if flat.end >= flat.start.saturating_add(2_u32) =>
            {
                let quote = if flat.kind == FlatKind::SingleQuoteScalar {
                    Token::SingleQuote
                } else {
                    Token::DoubleQuote
                };
                self.push_tok(
                    flat.start,
                    flat.start.saturating_add(1_u32),
                    quote,
                    TokenSignificance::Significant,
                );
                self.push_tok(
                    flat.end.saturating_sub(1_u32),
                    flat.end,
                    quote,
                    TokenSignificance::Significant,
                );
            }
            FlatKind::Stream
            | FlatKind::Document
            | FlatKind::BlockValue
            | FlatKind::FlowValue
            | FlatKind::BlockMapping
            | FlatKind::BlockMappingPair
            | FlatKind::BlockSequence
            | FlatKind::BlockSequenceItem
            | FlatKind::BlockScalar
            | FlatKind::FlowMapping
            | FlatKind::FlowPair
            | FlatKind::FlowSequence
            | FlatKind::PlainScalar
            | FlatKind::SingleQuoteScalar
            | FlatKind::DoubleQuoteScalar
            | FlatKind::BooleanScalar
            | FlatKind::FloatScalar
            | FlatKind::IntegerScalar
            | FlatKind::NullScalar
            | FlatKind::StringScalar
            | FlatKind::EscapeSequence
            | FlatKind::Alias
            | FlatKind::AliasName
            | FlatKind::Anchor
            | FlatKind::AnchorName
            | FlatKind::Tag
            | FlatKind::YamlDirective
            | FlatKind::YamlVersion
            | FlatKind::TagDirective
            | FlatKind::TagHandle
            | FlatKind::TagPrefix
            | FlatKind::ReservedDirective
            | FlatKind::DirectiveName
            | FlatKind::DirectiveParameter => {}
        }
    }

    /// Emit direct tokens contributed by flat node `idx`.
    fn collect_node_tokens(&mut self, idx: u32, flat: FlatYamlNode) {
        match flat.kind {
            FlatKind::Document => self.collect_document_tokens(idx, flat),
            FlatKind::FlowMapping => {
                self.collect_flow_collection_tokens(idx, flat, Token::LBrace, Token::RBrace);
            }
            FlatKind::FlowSequence => {
                self.collect_flow_collection_tokens(idx, flat, Token::LBracket, Token::RBracket);
            }
            FlatKind::BlockMappingPair | FlatKind::FlowPair => {
                self.collect_pair_tokens(idx, flat);
            }
            FlatKind::BlockSequenceItem
            | FlatKind::BlockScalar
            | FlatKind::Anchor
            | FlatKind::Alias
            | FlatKind::SingleQuoteScalar
            | FlatKind::DoubleQuoteScalar => self.collect_indicator_tokens(flat),
            FlatKind::Stream
            | FlatKind::BlockValue
            | FlatKind::FlowValue
            | FlatKind::BlockMapping
            | FlatKind::BlockSequence
            | FlatKind::PlainScalar
            | FlatKind::BooleanScalar
            | FlatKind::FloatScalar
            | FlatKind::IntegerScalar
            | FlatKind::NullScalar
            | FlatKind::StringScalar
            | FlatKind::EscapeSequence
            | FlatKind::AliasName
            | FlatKind::AnchorName
            | FlatKind::Tag
            | FlatKind::YamlDirective
            | FlatKind::YamlVersion
            | FlatKind::TagDirective
            | FlatKind::TagHandle
            | FlatKind::TagPrefix
            | FlatKind::ReservedDirective
            | FlatKind::DirectiveName
            | FlatKind::DirectiveParameter => {}
        }
    }
}

/// Lazily materialize all YAML lexical tokens and compute their exact `KindMask` in one linear pass.
pub(in super::super) fn scan_tokens(
    nodes: &[FlatYamlNode],
    comments: &[CommentSpan],
    source: SourceText<'_>,
) -> LazyYamlTokens {
    let mut collector = TokenCollector {
        source: source.0,
        bytes: source.0.as_bytes(),
        nodes,
        comments,
        tokens: Vec::with_capacity(nodes.len().saturating_add(comments.len())),
        mask: KindMask::EMPTY,
    };
    if collector
        .source
        .bytes()
        .any(|byte| byte.is_ascii_whitespace())
    {
        collector
            .mask
            .extend([syntax_types::kind_bits(Kind::Extra(Extra::Ws))]);
    }
    for (raw_idx, &flat) in nodes.iter().enumerate() {
        collector.collect_node_tokens(schemas::usize_to_u32(raw_idx), flat);
    }
    for &comment in comments {
        collector.push_tok(
            comment.start,
            comment.end,
            Token::Comment,
            TokenSignificance::Trivia,
        );
    }
    collector
        .tokens
        .sort_unstable_by_key(|tok| (tok.start, tok.end));
    LazyYamlTokens {
        tokens: collector.tokens.into_boxed_slice(),
        token_kinds: collector.mask,
    }
}

/// Cohesive token emitter applying `selection` and BOM shifting into `out`.
struct TokenOut<'a> {
    /// Target syntax-token output vector.
    out: &'a mut Vec<SyntaxToken>,
    /// Leading BOM byte shift.
    bom: Offset,
    /// Caller token filter selection.
    selection: TokenSelection,
}

impl TokenOut<'_> {
    /// Push `tok` into `self.out` when accepted by `self.selection`.
    #[inline]
    fn push_matching(&mut self, tok: ScannedYamlToken) {
        let include = match self.selection {
            TokenSelection::All => Flag::Raised,
            TokenSelection::SignificantOnly => {
                if tok.significance == TokenSignificance::Significant {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            TokenSelection::Only(mask) => mask[tok.kind],
        };
        if include == Flag::Raised {
            self.out.push(SyntaxToken {
                kind: tok.kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: schemas::u32_to_offset(tok.start, self.bom),
                    end: schemas::u32_to_offset(tok.end, self.bom),
                },
                significance: tok.significance,
            });
        }
    }

    /// Binary-search and append all tokens contained in `[start_local, end_local)` in `O(log T + k)`.
    fn emit_in_range(&mut self, tokens: &[ScannedYamlToken], start_local: u32, end_local: u32) {
        if start_local >= end_local {
            return;
        }
        let first_idx = tokens.partition_point(|tok| tok.end <= start_local);
        let Some(tail) = tokens.get(first_idx..) else {
            return;
        };
        for &tok in tail {
            if tok.start >= end_local {
                break;
            }
            if tok.start < start_local || tok.end > end_local {
                continue;
            }
            self.push_matching(tok);
        }
    }
}

/// Collect direct lexical tokens owned by `node` (excluding tokens inside direct child AST nodes).
pub(in super::super) fn direct_tokens(
    nodes: &[FlatYamlNode],
    node: YamlNode,
    tokens: &[ScannedYamlToken],
    bom: Offset,
    source_len: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let span = schemas::flat_node_span(flat, bom, source_len);
    let shift = u32::from(bom);
    let start_local = u32::from(span.start).saturating_sub(shift);
    let end_local = u32::from(span.end).saturating_sub(shift);
    let mut emitter = TokenOut {
        out,
        bom,
        selection,
    };
    let mut cursor = start_local;
    let mut child = node.0.saturating_add(1_u32);
    while child < flat.subtree_end {
        let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if child_flat.start > cursor {
            emitter.emit_in_range(tokens, cursor, child_flat.start.min(end_local));
        }
        cursor = cursor.max(child_flat.end);
        child = child_flat.subtree_end;
    }
    if cursor < end_local {
        emitter.emit_in_range(tokens, cursor, end_local);
    }
}

/// Binary-search and append all tokens contained in `span` matching `selection` in `O(log T + k)`.
pub(in super::super) fn span_tokens(
    tokens: &[ScannedYamlToken],
    span: ByteSpan,
    bom: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    if span.start >= span.end {
        return;
    }
    let shift = u32::from(bom);
    let start_local = u32::from(span.start).saturating_sub(shift);
    let end_local = u32::from(span.end).saturating_sub(shift);
    let mut emitter = TokenOut {
        out,
        bom,
        selection,
    };
    emitter.emit_in_range(tokens, start_local, end_local);
}

/// Append all tokens in `tokens` matching `selection` in one linear `O(T)` pass.
pub(in super::super) fn file_tokens(
    tokens: &[ScannedYamlToken],
    bom: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let mut emitter = TokenOut {
        out,
        bom,
        selection,
    };
    for &tok in tokens {
        emitter.push_matching(tok);
    }
}

/// Lazily materialize `#` comments in byte order into `out` with the leading `#` stripped from `body`.
pub(in super::super) fn collect_comments_into(
    comment_spans: &[CommentSpan],
    source: SourceText<'_>,
    bom: Offset,
    out: &mut Vec<RawComment>,
) {
    out.clear();
    if comment_spans.is_empty() {
        return;
    }
    out.reserve(comment_spans.len());
    for &comment in comment_spans {
        let start = schemas::u32_to_usize(comment.start);
        let body_start = if source.0.as_bytes().get(start) == Some(&b'#') {
            comment.start.saturating_add(1_u32).min(comment.end)
        } else {
            comment.start
        };
        out.push(RawComment {
            span: ByteSpan {
                start: schemas::u32_to_offset(comment.start, bom),
                end: schemas::u32_to_offset(comment.end, bom),
            },
            body: ByteSpan {
                start: schemas::u32_to_offset(body_start, bom),
                end: schemas::u32_to_offset(comment.end, bom),
            },
        });
    }
}
