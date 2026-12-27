//! Lexical token projection and lazy JSONC comment collection.

use super::super::schemas;
use super::super::types::{
    FlatJsonNode, FlatKind, JsonNode, LazyJsonTokens, ScannedJsonToken, SourceText,
};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use jsonc_parser::Scanner;
use jsonc_parser::common::Range;
use jsonc_parser::tokens::Token as Scanned;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Map a `jsonc_parser` scanned token to its JSON `KindBits`.
pub(in super::super) fn token_kind(token: &Scanned<'_>) -> KindBits {
    let mapped = match token {
        Scanned::OpenBrace => Token::OpenBrace,
        Scanned::CloseBrace => Token::CloseBrace,
        Scanned::OpenBracket => Token::OpenBracket,
        Scanned::CloseBracket => Token::CloseBracket,
        Scanned::Colon => Token::Colon,
        Scanned::Comma => Token::Comma,
        Scanned::String(_) | Scanned::Word(_) => Token::StringLit,
        Scanned::Number(_) => Token::NumberLit,
        Scanned::Boolean(_) => Token::BooleanLit,
        Scanned::Null => Token::NullLit,
        Scanned::CommentLine(_) => Token::LineComment,
        Scanned::CommentBlock(_) => Token::BlockComment,
    };
    syntax_types::kind_bits(Kind::Token(mapped))
}

/// Lazily scan all lexical tokens and compute their exact `KindMask` in one linear pass.
pub(in super::super) fn scan_tokens(source: SourceText<'_>) -> LazyJsonTokens {
    let mut tokens = Vec::with_capacity((source.0.len() / 4_usize).max(8_usize));
    let mut mask = KindMask::EMPTY;
    let mut prev_end = 0_usize;
    let ws_kind = syntax_types::kind_bits(Kind::Extra(Extra::Ws));
    let mut scanner = Scanner::new(source.0, &schemas::scanner_options());
    while let Ok(Some(token)) = scanner.scan() {
        let start = scanner.token_start();
        let end = scanner.token_end();
        if start > prev_end {
            mask.extend([ws_kind]);
            tokens.push(ScannedJsonToken {
                range: Range {
                    start: prev_end,
                    end: start,
                },
                kind: ws_kind,
                significance: TokenSignificance::Trivia,
            });
        }
        let kind = token_kind(&token);
        let significance = match token {
            Scanned::CommentLine(_) | Scanned::CommentBlock(_) => TokenSignificance::Trivia,
            Scanned::OpenBrace
            | Scanned::CloseBrace
            | Scanned::OpenBracket
            | Scanned::CloseBracket
            | Scanned::Colon
            | Scanned::Comma
            | Scanned::String(_)
            | Scanned::Word(_)
            | Scanned::Boolean(_)
            | Scanned::Number(_)
            | Scanned::Null => TokenSignificance::Significant,
        };
        mask.extend([kind]);
        tokens.push(ScannedJsonToken {
            range: Range { start, end },
            kind,
            significance,
        });
        prev_end = end;
    }
    if prev_end < source.0.len() {
        mask.extend([ws_kind]);
        tokens.push(ScannedJsonToken {
            range: Range {
                start: prev_end,
                end: source.0.len(),
            },
            kind: ws_kind,
            significance: TokenSignificance::Trivia,
        });
    }
    LazyJsonTokens {
        tokens: tokens.into_boxed_slice(),
        token_kinds: mask,
    }
}

/// Stateful token emitter appending filtered `ScannedJsonToken`s into `out`.
struct TokenEmitter<'a> {
    /// Full scanned token slice for the file.
    tokens: &'a [ScannedJsonToken],
    /// Leading BOM byte shift.
    bom: Offset,
    /// Caller's token selection filter.
    selection: TokenSelection,
    /// Destination token sink.
    out: &'a mut Vec<SyntaxToken>,
}

impl TokenEmitter<'_> {
    /// Push `tok` into `self.out` when accepted by `self.selection`.
    #[inline]
    fn push_matching(&mut self, tok: ScannedJsonToken) {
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
                span: schemas::range_span(tok.range, self.bom),
                significance: tok.significance,
            });
        }
    }

    /// Binary-search and append all tokens contained in `[start_local, end_local)` in `O(log T + k)`.
    fn emit_in_range(&mut self, start_local: usize, end_local: usize) {
        if start_local >= end_local {
            return;
        }
        let first_idx = self
            .tokens
            .partition_point(|tok| tok.range.end <= start_local);
        let Some(tail) = self.tokens.get(first_idx..) else {
            return;
        };
        for &tok in tail {
            if tok.range.start >= end_local {
                break;
            }
            if tok.range.start < start_local || tok.range.end > end_local {
                continue;
            }
            self.push_matching(tok);
        }
    }
}

/// Collect direct lexical tokens owned by `node` (excluding tokens inside direct child AST nodes).
pub(in super::super) fn direct_tokens(
    nodes: &[FlatJsonNode],
    node: JsonNode,
    tokens: &[ScannedJsonToken],
    bom: Offset,
    source_len: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let span = schemas::flat_node_span(flat, bom, source_len);
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let start_local = usize::try_from(u32::from(span.start))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let end_local = usize::try_from(u32::from(span.end))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let mut emitter = TokenEmitter {
        tokens,
        bom,
        selection,
        out,
    };
    let mut cursor = start_local;
    if matches!(
        flat.kind,
        FlatKind::JsonText | FlatKind::Object | FlatKind::Array | FlatKind::Member
    ) {
        let mut child = node.0.saturating_add(1_u32);
        while child < flat.subtree_end {
            let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            let child_start = schemas::u32_to_usize(child_flat.start);
            let child_end = schemas::u32_to_usize(child_flat.end);
            if child_start > cursor {
                emitter.emit_in_range(cursor, child_start.min(end_local));
            }
            cursor = cursor.max(child_end);
            child = child_flat.subtree_end;
        }
    }
    if cursor < end_local {
        emitter.emit_in_range(cursor, end_local);
    }
}

/// Binary-search and append all tokens contained in `span` matching `selection` in `O(log T + k)`.
pub(in super::super) fn span_tokens(
    tokens: &[ScannedJsonToken],
    span: ByteSpan,
    bom: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    if span.start >= span.end {
        return;
    }
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let start_local = usize::try_from(u32::from(span.start))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let end_local = usize::try_from(u32::from(span.end))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let mut emitter = TokenEmitter {
        tokens,
        bom,
        selection,
        out,
    };
    emitter.emit_in_range(start_local, end_local);
}

/// Append all tokens in `tokens` matching `selection` in one linear `O(T)` pass.
pub(in super::super) fn file_tokens(
    tokens: &[ScannedJsonToken],
    bom: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let mut emitter = TokenEmitter {
        tokens,
        bom,
        selection,
        out,
    };
    for &tok in tokens {
        emitter.push_matching(tok);
    }
}

/// Lazily scan JSONC line and block comments in byte order using `jsonc_parser::Scanner`.
pub(in super::super) fn collect_comments(source: SourceText<'_>, bom: Offset) -> Box<[RawComment]> {
    let mut out = Vec::with_capacity(8_usize);
    let mut scanner = Scanner::new(source.0, &schemas::scanner_options());
    while let Ok(Some(token)) = scanner.scan() {
        let start = scanner.token_start();
        let end = scanner.token_end();
        match token {
            Scanned::CommentLine(_) => {
                let body_start = start.saturating_add(2_usize).min(end);
                out.push(RawComment {
                    span: ByteSpan {
                        start: schemas::to_offset(start, bom),
                        end: schemas::to_offset(end, bom),
                    },
                    body: ByteSpan {
                        start: schemas::to_offset(body_start, bom),
                        end: schemas::to_offset(end, bom),
                    },
                });
            }
            Scanned::CommentBlock(_) => {
                let body_start = start.saturating_add(2_usize).min(end);
                let body_end = end.saturating_sub(2_usize).max(body_start);
                out.push(RawComment {
                    span: ByteSpan {
                        start: schemas::to_offset(start, bom),
                        end: schemas::to_offset(end, bom),
                    },
                    body: ByteSpan {
                        start: schemas::to_offset(body_start, bom),
                        end: schemas::to_offset(body_end, bom),
                    },
                });
            }
            Scanned::OpenBrace
            | Scanned::CloseBrace
            | Scanned::OpenBracket
            | Scanned::CloseBracket
            | Scanned::Colon
            | Scanned::Comma
            | Scanned::String(_)
            | Scanned::Word(_)
            | Scanned::Boolean(_)
            | Scanned::Number(_)
            | Scanned::Null => {}
        }
    }
    out.into_boxed_slice()
}
