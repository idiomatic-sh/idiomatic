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
use cssparser::{ParseError, Parser};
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
    /// Borrowed UTF-8 stylesheet text after any leading BOM.
    source: CssSource<'a>,
    /// Leading BOM byte shift.
    bom: Offset,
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
        self.push_bits(syntax_types::kind_bits(kind), field, span, significance);
    }

    /// Construct the canonical `cssparser::Parser` for one bounded source slice.
    fn make_parser(slice: &str) -> Parser<'_> {
        Parser::new(slice)
    }

    /// Tokenize source interval `[from, to)` into the active node's contiguous token slice.
    fn tokenize_interval(&mut self, from: SourcePos, to: SourcePos, field: FieldCode) {
        if to <= from {
            return;
        }
        let slice = self.source.0.get(from.0..to.0).unwrap_or_default();
        if slice.is_empty() {
            return;
        }
        let mut parser = Self::make_parser(slice);
        self.tokenize_parser(&mut parser, from, field);
    }

    /// Tokenize one bounded `cssparser::Parser` slice into `self.tokens`.
    fn tokenize_parser(&mut self, parser: &mut Parser<'_>, shift: SourcePos, field: FieldCode) {
        loop {
            let local_start = schemas::parser_pos(parser);
            let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
                break;
            };
            let local_end = schemas::parser_pos(parser);
            let abs_start = SourcePos(shift.0 + local_start.0);
            let abs_end = SourcePos(shift.0 + local_end.0);
            let kind = schemas::token_kind(&token);
            let sig = schemas::token_significance(&token);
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

            match schemas::token_pieces(&token) {
                TokenPieces::TwoDelims => {
                    let mid = SourcePos(abs_start.0 + 1);
                    self.push(
                        kind,
                        tok_field,
                        ByteSpan {
                            start: schemas::file_offset(self.bom, abs_start),
                            end: schemas::file_offset(self.bom, mid),
                        },
                        sig,
                    );
                    self.push(
                        kind,
                        tok_field,
                        ByteSpan {
                            start: schemas::file_offset(self.bom, mid),
                            end: schemas::file_offset(self.bom, abs_end),
                        },
                        sig,
                    );
                }
                TokenPieces::Whole => {
                    self.push(
                        kind,
                        tok_field,
                        ByteSpan {
                            start: schemas::file_offset(self.bom, abs_start),
                            end: schemas::file_offset(self.bom, abs_end),
                        },
                        sig,
                    );
                }
            }

            if schemas::is_opening_kind(kind) == Flag::Raised {
                self.tokenize_nested_block(parser, kind, abs_end, shift, field);
            }
        }
    }

    /// Enter one `cssparser` nested block (depth-capped by `cssparser::Parser`) and emit its closing token.
    fn tokenize_nested_block(
        &mut self,
        parser: &mut Parser<'_>,
        kind: Kind,
        abs_end: SourcePos,
        shift: SourcePos,
        field: FieldCode,
    ) {
        let mut inside_end = abs_end;
        let nested: Result<(), ParseError<()>> = parser.parse_nested_block(|inner| {
            self.tokenize_parser(inner, shift, field);
            inside_end = SourcePos(shift.0 + schemas::parser_pos(inner).0);
            Ok(())
        });
        let after = SourcePos(shift.0 + schemas::parser_pos(parser).0);
        if nested.is_ok() && after > inside_end {
            self.push(
                schemas::closing_token_kind(kind),
                FieldCode::NO_FIELD,
                ByteSpan {
                    start: schemas::file_offset(self.bom, inside_end),
                    end: schemas::file_offset(self.bom, after),
                },
                TokenSignificance::Significant,
            );
        }
    }

    /// Emit leading prefix tokens for `record` and return `(cursor_after_prefix, gap_field)`.
    fn emit_node_prefix(
        &mut self,
        record: &CssNodeRecord,
        node_start: SourcePos,
        node_end: SourcePos,
    ) -> (SourcePos, FieldCode) {
        let bom_shift = usize::try_from(u32::from(self.bom)).unwrap_or(0);
        match record.kind {
            Node::Function => {
                let slice = self
                    .source
                    .0
                    .get(node_start.0..node_end.0)
                    .unwrap_or_default();
                let mut parser = Self::make_parser(slice);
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
                    (open_end, FieldCode::from(Role::Value))
                } else {
                    (node_start, FieldCode::from(Role::Value))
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
                    (after_open, FieldCode::NO_FIELD)
                } else {
                    (node_start, FieldCode::NO_FIELD)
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
                    (after_brace, FieldCode::NO_FIELD)
                } else {
                    (node_start, FieldCode::NO_FIELD)
                }
            }
            Node::Declaration => {
                if let NodeOperator::Present { span, .. } = record.operator {
                    let val_start = SourcePos(
                        usize::try_from(u32::from(span.end))
                            .unwrap_or(0)
                            .saturating_sub(bom_shift),
                    );
                    self.tokenize_interval(node_start, val_start, FieldCode::from(Role::Name));
                    (val_start, FieldCode::from(Role::Value))
                } else {
                    (node_start, FieldCode::from(Role::Value))
                }
            }
            Node::AtRule => {
                let slice = self
                    .source
                    .0
                    .get(node_start.0..node_end.0)
                    .unwrap_or_default();
                let mut parser = Self::make_parser(slice);
                if parser.next_including_whitespace_and_comments().is_ok() {
                    let kw_end = SourcePos(node_start.0 + schemas::parser_pos(&parser).0);
                    self.tokenize_interval(node_start, kw_end, FieldCode::from(Role::Name));
                    (kw_end, FieldCode::NO_FIELD)
                } else {
                    (node_start, FieldCode::NO_FIELD)
                }
            }
            Node::Stylesheet | Node::QualifiedRule | Node::Prelude => {
                (node_start, FieldCode::NO_FIELD)
            }
        }
    }

    /// Tokenize all gaps between direct children of one node from `cursor` to `node_end`.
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
        while let NodeLink::Node(CssNode(child_id)) = child_link {
            let Some(child_rec) = nodes.get(usize::try_from(child_id).unwrap_or(usize::MAX)) else {
                break;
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
            if child_start > cursor {
                self.tokenize_interval(cursor, child_start, gap_field);
            }
            if child_end > cursor {
                cursor = child_end;
            }
            child_link = child_rec.next_sibling;
        }
        if node_end > cursor {
            self.tokenize_interval(cursor, node_end, gap_field);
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
        tokens: Vec::new(),
        token_kinds: KindMask::EMPTY,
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
        let (cursor, gap_field) = collector.emit_node_prefix(record, node_start, node_end);
        collector.tokenize_child_gaps(
            nodes,
            record.first_child,
            cursor,
            node_end,
            gap_field,
            bom_shift,
        );
        if record.kind == Node::Declaration
            && let Some(decl_tokens) = collector.tokens.get_mut(range_start..)
        {
            mark_declaration_important(decl_tokens, source, bom);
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

/// Tag the trailing `!important` keyword token on a `Declaration` slice with `Role::Important`.
fn mark_declaration_important(decl_tokens: &mut [SyntaxToken], source: CssSource<'_>, bom: Offset) {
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
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0);
    let bang_slice = source
        .0
        .get(
            usize::try_from(u32::from(bang_tok.span.start))
                .unwrap_or(0)
                .saturating_sub(shift)
                ..usize::try_from(u32::from(bang_tok.span.end))
                    .unwrap_or(0)
                    .saturating_sub(shift),
        )
        .unwrap_or_default();
    let kw_slice = source
        .0
        .get(
            usize::try_from(u32::from(kw_tok.span.start))
                .unwrap_or(0)
                .saturating_sub(shift)
                ..usize::try_from(u32::from(kw_tok.span.end))
                    .unwrap_or(0)
                    .saturating_sub(shift),
        )
        .unwrap_or_default();
    if bang_slice == IMPORTANT_BANG && kw_slice.eq_ignore_ascii_case(IMPORTANT_KEYWORD) {
        if let Some(slot) = decl_tokens.get_mut(kw_idx) {
            slot.field = FieldCode::from(Role::Important);
        }
        if let Some(slot) = decl_tokens.get_mut(bang_idx) {
            slot.field = FieldCode::NO_FIELD;
        }
    }
}
