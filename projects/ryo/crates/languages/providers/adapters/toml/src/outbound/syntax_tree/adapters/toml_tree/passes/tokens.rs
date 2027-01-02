//! Lazy lexical token projection and TOML `#` comment collection.

use super::super::constants::{EMPTY_TEXT, MAX_NESTING_DEPTH};
use super::super::schemas;
use super::super::types::{
    AstNodeLookup, LazyTomlTokens, NodeLink, SourceText, StringForm, TomlNodeId, TomlText,
    TomlTextBuf, TomlTreeArena,
};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK,
    KindMask, SyntaxToken, TokenProbe, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use toml_parser::decoder::ScalarKind;
use toml_parser::lexer::TokenKind;
use toml_parser::parser::{self, Event, EventKind, RecursionGuard};
use toml_parser::{ParseError, Source};

/// Stateful event classifier collecting ordered TOML lexical tokens.
struct TokenScanner<'a> {
    /// Validated UTF-8 TOML source text.
    source: SourceText<'a>,
    /// Leading BOM byte shift.
    bom: Offset,
    /// Reusable scalar decoding scratch buffer.
    decode_buf: TomlTextBuf,
    /// Collected lexical tokens in source order.
    tokens: Vec<SyntaxToken>,
    /// Bitset of observed token kinds.
    token_kinds: KindMask,
}

impl TokenScanner<'_> {
    /// Classify and record one `toml_parser` event.
    fn on_event(&mut self, event: Event) {
        let span = event.span();
        let form = event
            .encoding()
            .map_or(StringForm::Bare, schemas::read_encoding);
        let (kind, significance) = match event.kind() {
            EventKind::StdTableOpen => (
                Kind::Token(Token::StdTableOpen),
                TokenSignificance::Significant,
            ),
            EventKind::ArrayTableOpen => (
                Kind::Token(Token::ArrayTableOpen),
                TokenSignificance::Significant,
            ),
            EventKind::StdTableClose => (
                Kind::Token(Token::StdTableClose),
                TokenSignificance::Significant,
            ),
            EventKind::ArrayTableClose => (
                Kind::Token(Token::ArrayTableClose),
                TokenSignificance::Significant,
            ),
            EventKind::KeySep => (Kind::Token(Token::Dot), TokenSignificance::Significant),
            EventKind::KeyValSep => (Kind::Token(Token::Equals), TokenSignificance::Significant),
            EventKind::Scalar if form == StringForm::Bare => {
                let raw_slice = if let Some(sub) = self.source.0.get(span.start()..span.end()) {
                    TomlText(sub)
                } else {
                    TomlText(EMPTY_TEXT)
                };
                self.decode_buf.0.clear();
                if self.decode_buf.0.capacity() > 256_usize {
                    self.decode_buf.0.shrink_to(256_usize);
                }
                let raw = schemas::raw_from_form(raw_slice, form, span);
                let classified = raw.decode_scalar(&mut self.decode_buf.0, &mut |_: ParseError| {});
                let tok = match classified {
                    ScalarKind::Boolean(_) => Token::BooleanLit,
                    ScalarKind::Integer(_) => Token::IntegerLit,
                    ScalarKind::Float => Token::FloatLit,
                    ScalarKind::DateTime => Token::DatetimeLit,
                    ScalarKind::String => Token::ErrorLex,
                };
                (Kind::Token(tok), TokenSignificance::Significant)
            }
            EventKind::SimpleKey | EventKind::Scalar => (
                Kind::Token(schemas::string_token(form)),
                TokenSignificance::Significant,
            ),
            EventKind::ArrayOpen => (
                Kind::Token(Token::ArrayOpen),
                TokenSignificance::Significant,
            ),
            EventKind::ArrayClose => (
                Kind::Token(Token::ArrayClose),
                TokenSignificance::Significant,
            ),
            EventKind::InlineTableOpen => (
                Kind::Token(Token::InlineTableOpen),
                TokenSignificance::Significant,
            ),
            EventKind::InlineTableClose => (
                Kind::Token(Token::InlineTableClose),
                TokenSignificance::Significant,
            ),
            EventKind::ValueSep => (Kind::Token(Token::Comma), TokenSignificance::Significant),
            EventKind::Comment => (Kind::Token(Token::Comment), TokenSignificance::Trivia),
            EventKind::Newline => (Kind::Token(Token::Newline), TokenSignificance::Trivia),
            EventKind::Whitespace => (Kind::Extra(Extra::Ws), TokenSignificance::Trivia),
            EventKind::Error => (Kind::Token(Token::ErrorLex), TokenSignificance::Significant),
        };
        let bits = syntax_types::kind_bits(kind);
        self.token_kinds.extend([bits]);
        self.tokens.push(SyntaxToken {
            kind: bits,
            field: FieldCode::NO_FIELD,
            span: schemas::span_to_bytes(span, self.bom),
            significance,
        });
    }
}

/// Lazily collect ordered lexical tokens and their exact `KindMask` on first token query.
pub(in super::super) fn collect_tokens(source: SourceText<'_>, bom: Offset) -> LazyTomlTokens {
    let parser_src = Source::new(source.0);
    let lexed = parser_src.lex().into_vec();
    let mut scanner = TokenScanner {
        source,
        bom,
        decode_buf: TomlTextBuf(String::new()),
        tokens: Vec::with_capacity(lexed.len()),
        token_kinds: EMPTY_KIND_MASK,
    };
    {
        let mut receive = |event: Event| scanner.on_event(event);
        let mut guard = RecursionGuard::new(&mut receive, MAX_NESTING_DEPTH);
        parser::parse_document(&lexed, &mut guard, &mut |_: ParseError| {});
    }
    LazyTomlTokens {
        tokens: scanner.tokens.into_boxed_slice(),
        token_kinds: scanner.token_kinds,
    }
}

/// Collect direct lexical tokens owned by `node_id` (excluding tokens inside direct child AST nodes).
pub(in super::super) fn direct_tokens(
    arena: &TomlTreeArena,
    stored_tokens: &[SyntaxToken],
    node_id: TomlNodeId,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let AstNodeLookup::Found(node) = schemas::node_at(arena, node_id) else {
        return;
    };
    let owner_span = node.span;
    let mut child_spans: Vec<ByteSpan> = Vec::with_capacity(8_usize);
    let mut cursor = node.first_child;
    while let NodeLink::Node(child_id) = cursor {
        if let AstNodeLookup::Found(child) = schemas::node_at(arena, child_id) {
            child_spans.push(child.span);
            cursor = child.next_sibling;
        } else {
            break;
        }
    }
    let first_idx = stored_tokens.partition_point(|tok| tok.span.end <= owner_span.start);
    let Some(tail) = stored_tokens.get(first_idx..) else {
        return;
    };
    for &tok in tail {
        if tok.span.start >= owner_span.end {
            break;
        }
        if is_inside_any(tok.span, &child_spans) == Flag::Raised {
            continue;
        }
        if selection[TokenProbe {
            kind: tok.kind,
            significance: tok.significance,
        }] == Flag::Lowered
        {
            continue;
        }
        out.push(tok);
    }
}

/// Append all tokens from a span-sorted `tokens` slice contained within `span` and accepted by
/// `selection` into `out` in `O(log T + k)` time using `partition_point`.
pub(in super::super) fn slice_tokens_in_span(
    tokens: &[SyntaxToken],
    span: ByteSpan,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    if span.start >= span.end {
        return;
    }
    let first_idx = tokens.partition_point(|token| token.span.start < span.start);
    let Some(tail) = tokens.get(first_idx..) else {
        return;
    };
    for &token in tail {
        if token.span.start >= span.end {
            break;
        }
        if token.span.end <= span.end
            && selection[TokenProbe {
                kind: token.kind,
                significance: token.significance,
            }] == Flag::Raised
        {
            out.push(token);
        }
    }
}

/// Return `Flag::Raised` when `span` falls inside any direct child AST span.
fn is_inside_any(span: ByteSpan, children: &[ByteSpan]) -> Flag {
    let idx = children.partition_point(|child| child.end <= span.start);
    if children
        .get(idx)
        .is_some_and(|child| span.start >= child.start && span.end <= child.end)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Lazily scan TOML `#` line comments in byte order using `toml_parser::Source::lex`.
pub(in super::super) fn collect_comments(source: SourceText<'_>, bom: Offset) -> Box<[RawComment]> {
    let mut out = Vec::with_capacity(8_usize);
    let parser_src = Source::new(source.0);
    for token in parser_src.lex() {
        if token.kind() == TokenKind::Comment {
            let span = token.span();
            let body_start = span.start().saturating_add(1_usize).min(span.end());
            out.push(RawComment {
                span: ByteSpan {
                    start: schemas::to_offset(span.start(), bom),
                    end: schemas::to_offset(span.end(), bom),
                },
                body: ByteSpan {
                    start: schemas::to_offset(body_start, bom),
                    end: schemas::to_offset(span.end(), bom),
                },
            });
        }
    }
    out.into_boxed_slice()
}
