//! Lexical token projection and lazy JSONC comment collection.

use super::super::schemas;
use super::super::types::{JsonNode, LazyJsonTokens, SourceText};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use jsonc_parser::Scanner;
use jsonc_parser::common::Range;
use jsonc_parser::tokens::Token as Scanned;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SyntaxToken, TokenProbe, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::FlatNode;
use ryo_parser_json::{JsonField, JsonNodeKind};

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
pub(in super::super) fn scan_tokens(source: SourceText<'_>, bom: Offset) -> LazyJsonTokens {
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
            tokens.push(SyntaxToken {
                kind: ws_kind,
                field: FieldCode::NO_FIELD,
                span: schemas::range_span(
                    Range {
                        start: prev_end,
                        end: start,
                    },
                    bom,
                ),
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
        tokens.push(SyntaxToken {
            kind,
            field: FieldCode::NO_FIELD,
            span: schemas::range_span(Range { start, end }, bom),
            significance,
        });
        prev_end = end;
    }
    if prev_end < source.0.len() {
        mask.extend([ws_kind]);
        tokens.push(SyntaxToken {
            kind: ws_kind,
            field: FieldCode::NO_FIELD,
            span: schemas::range_span(
                Range {
                    start: prev_end,
                    end: source.0.len(),
                },
                bom,
            ),
            significance: TokenSignificance::Trivia,
        });
    }
    LazyJsonTokens {
        tokens: tokens.into_boxed_slice(),
        token_kinds: mask,
    }
}

/// Collect direct lexical tokens owned by `node` (excluding tokens inside direct child AST nodes).
pub(in super::super) fn direct_tokens(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    tokens: &[SyntaxToken],
    bom: Offset,
    source_len: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return;
    };
    let span = schemas::flat_node_span(flat, bom, source_len);
    let mut cursor = span.start;
    if matches!(
        flat.kind(),
        JsonNodeKind::JsonText | JsonNodeKind::Object | JsonNodeKind::Array | JsonNodeKind::Member
    ) {
        let end_idx = u32::from(flat.subtree_end());
        let mut child = node.0.saturating_add(1_u32);
        while child < end_idx {
            let Some(&child_flat) = nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            let child_span = schemas::flat_node_span(child_flat, bom, source_len);
            if child_span.start > cursor {
                out.extend(slice_tokens_in_span(
                    tokens,
                    ByteSpan {
                        start: cursor,
                        end: child_span.start.min(span.end),
                    },
                    selection,
                ));
            }
            cursor = cursor.max(child_span.end);
            child = u32::from(child_flat.subtree_end());
        }
    }
    if cursor < span.end {
        out.extend(slice_tokens_in_span(
            tokens,
            ByteSpan {
                start: cursor,
                end: span.end,
            },
            selection,
        ));
    }
}

/// Yield all tokens from a span-sorted `tokens` slice contained within `span` and accepted by
/// `selection` in `O(log T + k)` time using `partition_point`.
fn slice_tokens_in_span(
    tokens: &[SyntaxToken],
    span: ByteSpan,
    selection: TokenSelection,
) -> impl Iterator<Item = SyntaxToken> + '_ {
    let tail = if span.start < span.end {
        let first_idx = tokens.partition_point(|token| token.span.start < span.start);
        match tokens.get(first_idx..) {
            Some(slice) => slice,
            None => &[],
        }
    } else {
        &[]
    };
    tail.iter()
        .copied()
        .take_while(move |token| token.span.start < span.end)
        .filter(move |token| {
            token.span.end <= span.end
                && selection[TokenProbe {
                    kind: token.kind,
                    significance: token.significance,
                }] == Flag::Raised
        })
}

/// Collect all file tokens matching `selection` into `out`.
pub(in super::super) fn push_file_tokens(
    tokens: &[SyntaxToken],
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    for &tok in tokens {
        if selection[TokenProbe {
            kind: tok.kind,
            significance: tok.significance,
        }] == Flag::Raised
        {
            out.push(tok);
        }
    }
}

/// Collect tokens within `span` (or `node`'s full span when `span` is empty) matching `selection`.
pub(in super::super) fn push_span_tokens(
    nodes: &[FlatNode<JsonNodeKind, JsonField>],
    node: JsonNode,
    tokens: &[SyntaxToken],
    span: ByteSpan,
    bom: Offset,
    source_len: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let target = if span.start < span.end {
        span
    } else {
        schemas::node_span(nodes, node, bom, source_len)
    };
    out.extend(slice_tokens_in_span(tokens, target, selection));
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
