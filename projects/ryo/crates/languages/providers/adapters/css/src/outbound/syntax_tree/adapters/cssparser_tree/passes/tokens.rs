//! Lazy lexical token extraction and `!important` classification for `cssparser_tree`.

use super::super::constants::{IMPORTANT_BANG, IMPORTANT_KEYWORD};
use super::super::schemas;
use super::super::types::{
    CssNode, CssNodeRecord, CssSource, LazyCssTokens, NodeLink, SourcePos, TokenIndex, TokenPieces,
    TokenRange,
};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as Lexeme;
use cssparser::{Parser, Token};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, NodeOperator, SyntaxToken, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Shared mutable output buffers populated during one lazy lexical token pass.
struct TokenCollector<'a> {
    /// Contiguous direct tokens grouped by owning `CssNode` index.
    tokens: Vec<SyntaxToken>,
    /// Exact bitset of observed lexical token kinds across the stylesheet.
    token_kinds: KindMask,
    /// Reusable stack of open block closing delimiters across interval scans.
    open_blocks: Vec<Kind>,
    /// Borrowed UTF-8 stylesheet text after any leading BOM.
    source: CssSource<'a>,
    /// Leading BOM byte shift.
    bom: Offset,
}

/// Optional leading interval to tokenize after emitting a node's prefix tokens.
enum PrefixInterval {
    /// No additional prefix interval requires tokenization.
    None,
    /// Tokenize `[from, to)` with `field`.
    Span {
        /// Inclusive source start offset.
        from: SourcePos,
        /// Exclusive source end offset.
        to: SourcePos,
        /// Role field assigned to non-punctuation tokens in this prefix span.
        field: FieldCode,
    },
}

/// Active state of the single-loop child-gap tokenizer for one `CssNode`.
enum GapScan<'a> {
    /// Advance to the next child gap or final tail gap.
    SeekNext,
    /// Scanning tokens inside one disjoint gap slice.
    Scanning {
        /// Bounded parser over `slice[rel_shift..]`.
        parser: Parser<'a>,
        /// Full gap slice starting at `from`.
        slice: &'a str,
        /// Gap start offset inside `self.source`.
        from: SourcePos,
        /// Current offset inside `slice`.
        rel_shift: usize,
    },
}

impl TokenCollector<'_> {
    /// Append one token with pre-encoded `KindBits` and record it in `token_kinds`.
    #[inline]
    fn push_bits(
        &mut self,
        bits: KindBits,
        field: FieldCode,
        span: ByteSpan,
        significance: TokenSignificance,
    ) {
        self.token_kinds.extend([bits]);
        self.tokens.push(SyntaxToken {
            kind: bits,
            field,
            span,
            significance,
        });
    }

    /// Append one token classified as a `Kind`.
    #[inline]
    fn push(
        &mut self,
        kind: Kind,
        field: FieldCode,
        span: ByteSpan,
        significance: TokenSignificance,
    ) {
        let bits = syntax_types::kind_bits(kind);
        self.token_kinds.extend([bits]);
        self.tokens.push(SyntaxToken {
            kind: bits,
            field,
            span,
            significance,
        });
    }

    /// Tokenize source interval `[from, to)` into the active node's contiguous token slice.
    fn tokenize_interval(&mut self, from: SourcePos, to: SourcePos, field: FieldCode) {
        if to <= from {
            return;
        }
        let Some(slice) = self.source.0.get(from.0..to.0) else {
            return;
        };
        if slice.is_empty() {
            return;
        }
        self.open_blocks.clear();
        if self.open_blocks.capacity() > 64_usize {
            self.open_blocks.shrink_to(64_usize);
        }
        let mut rel_shift = 0_usize;
        let mut parser = schemas::make_parser(slice);
        loop {
            let local_start = schemas::parser_pos(&parser);
            let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
                break;
            };
            let local_end = schemas::parser_pos(&parser);
            let abs_start = SourcePos(from.0 + rel_shift + local_start.0);
            let abs_end = SourcePos(from.0 + rel_shift + local_end.0);
            let kind = schemas::token_kind(&token);
            if self.open_blocks.last() == Some(&kind)
                && let Some(close_kind) = self.open_blocks.pop()
            {
                let bits = syntax_types::kind_bits(close_kind);
                self.token_kinds.extend([bits]);
                self.tokens.push(SyntaxToken {
                    kind: bits,
                    field: FieldCode::NO_FIELD,
                    span: ByteSpan {
                        start: schemas::file_offset(self.bom, abs_start),
                        end: schemas::file_offset(self.bom, abs_end),
                    },
                    significance: TokenSignificance::Significant,
                });
                continue;
            }
            self.emit_token(&token, kind, abs_start, abs_end, field);
            if schemas::is_opening_kind(kind) == Flag::Raised {
                self.open_blocks.push(schemas::closing_token_kind(kind));
                rel_shift = rel_shift.saturating_add(local_end.0);
                let Some(rest) = slice.get(rel_shift..) else {
                    break;
                };
                parser = schemas::make_parser(rest);
            }
        }
    }

    /// Emit one classified `cssparser::Token` (splitting two-character match delims).
    fn emit_token(
        &mut self,
        token: &Token<'_>,
        kind: Kind,
        abs_start: SourcePos,
        abs_end: SourcePos,
        field: FieldCode,
    ) {
        let sig = schemas::token_significance(token);
        let tok_field = if sig == TokenSignificance::Trivia
            || matches!(
                kind,
                Kind::Token(
                    Lexeme::Colon
                        | Lexeme::Semicolon
                        | Lexeme::LeftCurly
                        | Lexeme::RightCurly
                        | Lexeme::RightParenthesis
                        | Lexeme::RightSquare
                )
            ) {
            FieldCode::NO_FIELD
        } else {
            field
        };
        let bits = syntax_types::kind_bits(kind);
        self.token_kinds.extend([bits]);

        match schemas::token_pieces(token) {
            TokenPieces::TwoDelims => {
                let mid = SourcePos(abs_start.0 + 1);
                self.tokens.push(SyntaxToken {
                    kind: bits,
                    field: tok_field,
                    span: ByteSpan {
                        start: schemas::file_offset(self.bom, abs_start),
                        end: schemas::file_offset(self.bom, mid),
                    },
                    significance: sig,
                });
                self.tokens.push(SyntaxToken {
                    kind: bits,
                    field: tok_field,
                    span: ByteSpan {
                        start: schemas::file_offset(self.bom, mid),
                        end: schemas::file_offset(self.bom, abs_end),
                    },
                    significance: sig,
                });
            }
            TokenPieces::Whole => {
                self.tokens.push(SyntaxToken {
                    kind: bits,
                    field: tok_field,
                    span: ByteSpan {
                        start: schemas::file_offset(self.bom, abs_start),
                        end: schemas::file_offset(self.bom, abs_end),
                    },
                    significance: sig,
                });
            }
        }
    }

    /// Emit leading prefix tokens for `record` and return `(prefix_interval, cursor_after_prefix, gap_field)`.
    fn emit_node_prefix(
        &mut self,
        record: &CssNodeRecord,
        node_start: SourcePos,
        node_end: SourcePos,
    ) -> (PrefixInterval, SourcePos, FieldCode) {
        let bom_shift = usize::try_from(u32::from(self.bom)).unwrap_or(0);
        let default_field = match record.kind {
            Node::Function | Node::Declaration => FieldCode::from(Role::Value),
            Node::SimpleBlock
            | Node::Block
            | Node::AtRule
            | Node::Stylesheet
            | Node::QualifiedRule
            | Node::Prelude => FieldCode::NO_FIELD,
        };
        match record.kind {
            Node::Function => {
                if let Some(slice) = self.source.0.get(node_start.0..node_end.0) {
                    let mut parser = schemas::make_parser(slice);
                    if let Ok(token) = parser.next_including_whitespace_and_comments().cloned() {
                        let open_end = SourcePos(node_start.0 + schemas::parser_pos(&parser).0);
                        self.push(
                            schemas::token_kind(&token),
                            FieldCode::from(Role::Name),
                            ByteSpan {
                                start: schemas::file_offset(self.bom, node_start),
                                end: schemas::file_offset(self.bom, open_end),
                            },
                            TokenSignificance::Significant,
                        );
                        return (PrefixInterval::None, open_end, default_field);
                    }
                }
            }
            Node::SimpleBlock => {
                if let NodeOperator::Present { kind, span, .. } = record.operator {
                    self.push_bits(
                        kind,
                        FieldCode::NO_FIELD,
                        span,
                        TokenSignificance::Significant,
                    );
                    let after_open = SourcePos(
                        usize::try_from(u32::from(span.end))
                            .unwrap_or(0)
                            .saturating_sub(bom_shift),
                    );
                    return (PrefixInterval::None, after_open, default_field);
                }
            }
            Node::Block => {
                if self.source.0.as_bytes().get(node_start.0) == Some(&b'{') {
                    let after_brace = SourcePos(node_start.0 + 1);
                    self.push(
                        Kind::Token(Lexeme::LeftCurly),
                        FieldCode::NO_FIELD,
                        ByteSpan {
                            start: schemas::file_offset(self.bom, node_start),
                            end: schemas::file_offset(self.bom, after_brace),
                        },
                        TokenSignificance::Significant,
                    );
                    return (PrefixInterval::None, after_brace, default_field);
                }
            }
            Node::Declaration => {
                if let NodeOperator::Present { span, .. } = record.operator {
                    let val_start = SourcePos(
                        usize::try_from(u32::from(span.end))
                            .unwrap_or(0)
                            .saturating_sub(bom_shift),
                    );
                    return (
                        PrefixInterval::Span {
                            from: node_start,
                            to: val_start,
                            field: FieldCode::from(Role::Name),
                        },
                        val_start,
                        default_field,
                    );
                }
            }
            Node::AtRule => {
                if let Some(slice) = self.source.0.get(node_start.0..node_end.0) {
                    let mut parser = schemas::make_parser(slice);
                    if parser.next_including_whitespace_and_comments().is_ok() {
                        let kw_end = SourcePos(node_start.0 + schemas::parser_pos(&parser).0);
                        return (
                            PrefixInterval::Span {
                                from: node_start,
                                to: kw_end,
                                field: FieldCode::from(Role::Name),
                            },
                            kw_end,
                            default_field,
                        );
                    }
                }
            }
            Node::Stylesheet | Node::QualifiedRule | Node::Prelude => {}
        }
        (PrefixInterval::None, node_start, default_field)
    }

    /// Tokenize all gaps between direct children of one node in a single flat loop.
    fn tokenize_child_gaps(
        &mut self,
        nodes: &[CssNodeRecord],
        first_child: NodeLink,
        mut cursor: SourcePos,
        node_end: SourcePos,
        gap_field: FieldCode,
        bom_shift: usize,
    ) {
        let mut child_link = first_child;
        let mut tail_done = Flag::Lowered;
        let mut scan = GapScan::SeekNext;
        loop {
            match &mut scan {
                GapScan::SeekNext => {
                    let next_bounds = if let NodeLink::Node(CssNode(child_id)) = child_link {
                        let Some(child_rec) =
                            nodes.get(usize::try_from(child_id).unwrap_or(usize::MAX))
                        else {
                            child_link = NodeLink::None;
                            continue;
                        };
                        let child_start = SourcePos(
                            usize::try_from(u32::from(child_rec.span.start))
                                .unwrap_or(0)
                                .saturating_sub(bom_shift),
                        );
                        let child_end = SourcePos(
                            usize::try_from(u32::from(child_rec.span.end))
                                .unwrap_or(0)
                                .saturating_sub(bom_shift),
                        );
                        child_link = child_rec.next_sibling;
                        let gap_from = cursor;
                        if child_end > cursor {
                            cursor = child_end;
                        }
                        (child_start > gap_from).then_some((gap_from, child_start))
                    } else if tail_done == Flag::Lowered {
                        tail_done = Flag::Raised;
                        (node_end > cursor).then_some((cursor, node_end))
                    } else {
                        break;
                    };
                    if let Some((from, to)) = next_bounds
                        && let Some(slice) = self.source.0.get(from.0..to.0)
                        && !slice.is_empty()
                    {
                        self.open_blocks.clear();
                        if self.open_blocks.capacity() > 64_usize {
                            self.open_blocks.shrink_to(64_usize);
                        }
                        scan = GapScan::Scanning {
                            parser: schemas::make_parser(slice),
                            slice,
                            from,
                            rel_shift: 0_usize,
                        };
                    }
                }
                GapScan::Scanning {
                    parser,
                    slice,
                    from,
                    rel_shift,
                } => {
                    let local_start = schemas::parser_pos(parser);
                    let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
                        scan = GapScan::SeekNext;
                        continue;
                    };
                    let local_end = schemas::parser_pos(parser);
                    let abs_start = SourcePos(from.0 + *rel_shift + local_start.0);
                    let abs_end = SourcePos(from.0 + *rel_shift + local_end.0);
                    let kind = schemas::token_kind(&token);
                    if self.open_blocks.last() == Some(&kind)
                        && let Some(close_kind) = self.open_blocks.pop()
                    {
                        let bits = syntax_types::kind_bits(close_kind);
                        self.token_kinds.extend([bits]);
                        self.tokens.push(SyntaxToken {
                            kind: bits,
                            field: FieldCode::NO_FIELD,
                            span: ByteSpan {
                                start: schemas::file_offset(self.bom, abs_start),
                                end: schemas::file_offset(self.bom, abs_end),
                            },
                            significance: TokenSignificance::Significant,
                        });
                        continue;
                    }
                    self.emit_token(&token, kind, abs_start, abs_end, gap_field);
                    if schemas::is_opening_kind(kind) == Flag::Raised {
                        self.open_blocks.push(schemas::closing_token_kind(kind));
                        *rel_shift = rel_shift.saturating_add(local_end.0);
                        if let Some(rest) = slice.get(*rel_shift..) {
                            *parser = schemas::make_parser(rest);
                        } else {
                            scan = GapScan::SeekNext;
                        }
                    }
                }
            }
        }
    }

    /// Tag the trailing `!important` keyword token on a `Declaration` slice with `Role::Important`.
    fn mark_declaration_important(&mut self, range_start: usize) {
        let Some(decl_tokens) = self.tokens.get_mut(range_start..) else {
            return;
        };
        let mut last_sig_idx = None;
        let mut prev_sig_idx = None;
        for (idx, tok) in decl_tokens.iter().enumerate().rev() {
            if tok.significance == TokenSignificance::Trivia {
                continue;
            }
            if last_sig_idx.is_none() {
                last_sig_idx = Some(idx);
            } else {
                prev_sig_idx = Some(idx);
                break;
            }
        }
        let (Some(kw_idx), Some(bang_idx)) = (last_sig_idx, prev_sig_idx) else {
            return;
        };
        let (Some(&kw_tok), Some(&bang_tok)) = (decl_tokens.get(kw_idx), decl_tokens.get(bang_idx))
        else {
            return;
        };
        let ident_bits = syntax_types::kind_bits(Kind::Token(Lexeme::Ident));
        let delim_bits = syntax_types::kind_bits(Kind::Token(Lexeme::Delim));
        if kw_tok.kind != ident_bits || bang_tok.kind != delim_bits {
            return;
        }
        let shift = usize::try_from(u32::from(self.bom)).unwrap_or(0);
        let Some(bang_slice) = self.source.0.get(
            usize::try_from(u32::from(bang_tok.span.start))
                .unwrap_or(0)
                .saturating_sub(shift)
                ..usize::try_from(u32::from(bang_tok.span.end))
                    .unwrap_or(0)
                    .saturating_sub(shift),
        ) else {
            return;
        };
        let Some(kw_slice) = self.source.0.get(
            usize::try_from(u32::from(kw_tok.span.start))
                .unwrap_or(0)
                .saturating_sub(shift)
                ..usize::try_from(u32::from(kw_tok.span.end))
                    .unwrap_or(0)
                    .saturating_sub(shift),
        ) else {
            return;
        };
        if bang_slice == IMPORTANT_BANG && kw_slice.eq_ignore_ascii_case(IMPORTANT_KEYWORD) {
            if let Some(slot) = decl_tokens.get_mut(kw_idx) {
                slot.field = FieldCode::from(Role::Important);
            }
            if let Some(slot) = decl_tokens.get_mut(bang_idx) {
                slot.field = FieldCode::NO_FIELD;
            }
        }
    }
}

/// Lazily materialize per-node direct lexical tokens and exact `KindMask` in O(N + T).
pub(in super::super) fn collect_tokens(
    nodes: &[CssNodeRecord],
    source: CssSource<'_>,
    bom: Offset,
) -> LazyCssTokens {
    let mut collector = TokenCollector {
        tokens: Vec::with_capacity(nodes.len().saturating_mul(2_usize)),
        token_kinds: KindMask::EMPTY,
        open_blocks: Vec::with_capacity(8_usize),
        source,
        bom,
    };
    let mut ranges = Vec::with_capacity(nodes.len());
    let bom_shift = usize::try_from(u32::from(bom)).unwrap_or(0);

    for (idx, record) in nodes.iter().enumerate() {
        let range_start = collector.tokens.len();
        if idx == 0 && u32::from(bom) > 0 {
            collector.push(
                Kind::Extra(Extra::ByteOrderMark),
                FieldCode::NO_FIELD,
                ByteSpan {
                    start: Offset::from(0_u32),
                    end: bom,
                },
                TokenSignificance::Trivia,
            );
        }
        let node_start = if idx == 0 {
            SourcePos(0)
        } else {
            SourcePos(
                usize::try_from(u32::from(record.span.start))
                    .unwrap_or(0)
                    .saturating_sub(bom_shift),
            )
        };
        let node_end = SourcePos(
            usize::try_from(u32::from(record.span.end))
                .unwrap_or(0)
                .saturating_sub(bom_shift),
        );
        let (prefix_interval, cursor, gap_field) =
            collector.emit_node_prefix(record, node_start, node_end);
        if let PrefixInterval::Span { from, to, field } = prefix_interval {
            collector.tokenize_interval(from, to, field);
        }
        collector.tokenize_child_gaps(
            nodes,
            record.first_child,
            cursor,
            node_end,
            gap_field,
            bom_shift,
        );
        if record.kind == Node::Declaration {
            collector.mark_declaration_important(range_start);
        }
        ranges.push(TokenRange {
            start: TokenIndex(u32::try_from(range_start).unwrap_or(u32::MAX)),
            end: TokenIndex(u32::try_from(collector.tokens.len()).unwrap_or(u32::MAX)),
        });
    }

    LazyCssTokens {
        tokens: collector.tokens.into_boxed_slice(),
        ranges: ranges.into_boxed_slice(),
        token_kinds: collector.token_kinds,
    }
}
