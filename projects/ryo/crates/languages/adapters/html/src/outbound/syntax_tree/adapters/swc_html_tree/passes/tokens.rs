//! HTML5 tokenizer wrapper, direct lexical token projection, and lazy DOM comment collection.

use super::super::schemas;
use super::super::types::{HtmlInner, HtmlNode, NativeTokenKind, SourceText, TokenBuffer};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use swc_common::BytePos;
use swc_common::input::StringInput;
use swc_html_ast::{Child, Document, Token as NativeToken};
use swc_html_parser::error::Error;
use swc_html_parser::lexer::{Lexer, State};
use swc_html_parser::parser::input::ParserInput as _;
use swc_html_parser::parser::{PResult, Parser, ParserConfig};

/// Construct a 1-based SWC `StringInput` covering `source`.
fn make_input(source: SourceText<'_>) -> StringInput<'_> {
    let len_u32 = u32::try_from(source.0.len()).unwrap_or(u32::MAX);
    StringInput::new(
        source.0,
        BytePos(1_u32),
        BytePos(len_u32.saturating_add(1_u32)),
    )
}

/// Construct the single canonical HTML5 `Lexer` over `source`.
fn make_lexer(source: SourceText<'_>) -> Lexer<'_, StringInput<'_>> {
    Lexer::new(make_input(source))
}

/// Parse an HTML5 document with `swc_html_parser`.
pub(in super::super) fn parse_document(source: SourceText<'_>) -> (PResult<Document>, Vec<Error>) {
    let lexer = make_lexer(source);
    let mut parser = Parser::new(
        lexer,
        ParserConfig {
            scripting_enabled: true,
            ..ParserConfig::default()
        },
    );
    let doc = parser.parse_document();
    let errors = parser.take_errors();
    (doc, errors)
}

/// Advance the lexer's rawtext/rcdata/script state after a non-self-closing start tag.
#[inline]
fn update_lexer_state<'a>(lexer: &mut Lexer<'a, StringInput<'a>>, token: &NativeToken) {
    if let NativeToken::StartTag {
        tag_name,
        is_self_closing: false,
        ..
    } = token
    {
        match tag_name.as_ref() {
            "title" | "textarea" => {
                lexer.set_last_start_tag_name(tag_name);
                lexer.set_input_state(State::Rcdata);
            }
            "style" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript" => {
                lexer.set_last_start_tag_name(tag_name);
                lexer.set_input_state(State::Rawtext);
            }
            "script" => {
                lexer.set_last_start_tag_name(tag_name);
                lexer.set_input_state(State::ScriptData);
            }
            "plaintext" => {
                lexer.set_input_state(State::PlainText);
            }
            _ => {}
        }
    }
}

/// Zero-allocation lexical scan computing the exact `KindMask` of present HTML token kinds.
pub(in super::super) fn scan_token_kinds(source: SourceText<'_>) -> KindMask {
    const ALL_PRESENT_BITS: u8 = 0b1_1111_u8;
    let mut mask = KindMask::EMPTY;
    let mut seen_bits = 0_u8;
    let mut lexer = make_lexer(source);
    while let Some(token) = lexer.next() {
        if let NativeTokenKind::Token(kind) = schemas::native_token_kind(&token.token)
            && !token.span.is_dummy()
        {
            mask.extend([syntax_types::kind_bits(Kind::Token(kind))]);
            let bit = match kind {
                Token::Doctype => 1_u8 << 0_u32,
                Token::StartTag => 1_u8 << 1_u32,
                Token::EndTag => 1_u8 << 2_u32,
                Token::Comment => 1_u8 << 3_u32,
                Token::Characters => 1_u8 << 4_u32,
                Token::ErrorLex => 0_u8,
            };
            seen_bits |= bit;
            if seen_bits == ALL_PRESENT_BITS {
                break;
            }
        }
        update_lexer_state(&mut lexer, &token.token);
    }
    mask
}

/// Tokenize `source` with `swc_html_parser::lexer::Lexer` and record coalesced tokens into `tokens`.
pub(in super::super) fn scan_tokens(source: SourceText<'_>, bom: Offset, tokens: &mut TokenBuffer) {
    let mut lexer = make_lexer(source);
    while let Some(token) = lexer.next() {
        if let NativeTokenKind::Token(kind) = schemas::native_token_kind(&token.token)
            && !token.span.is_dummy()
        {
            let span = schemas::span_to_byte_span(token.span, bom);
            if kind == Token::Characters
                && let (Some(last_span), Some(last_meta)) =
                    (tokens.spans.last_mut(), tokens.meta.last_mut())
                && matches!(TokenBuffer::unpack_meta(*last_meta), (Token::Characters, _))
                && span.start <= last_span.end
            {
                last_span.end = last_span.end.max(span.end);
                let (_, last_sig) = TokenBuffer::unpack_meta(*last_meta);
                if last_sig == TokenSignificance::Trivia
                    && has_non_html_ws(source.0, bom, span) == Flag::Raised
                {
                    *last_meta =
                        TokenBuffer::pack_meta(Token::Characters, TokenSignificance::Significant);
                }
            } else {
                let significance = match kind {
                    Token::Comment => TokenSignificance::Trivia,
                    Token::Characters => {
                        if has_non_html_ws(source.0, bom, span) == Flag::Raised {
                            TokenSignificance::Significant
                        } else {
                            TokenSignificance::Trivia
                        }
                    }
                    Token::Doctype | Token::StartTag | Token::EndTag | Token::ErrorLex => {
                        TokenSignificance::Significant
                    }
                };
                tokens.push(kind, span, significance);
            }
        }
        update_lexer_state(&mut lexer, &token.token);
    }
}

/// Return `Flag::Raised` if the slice for `span` contains any non-HTML-whitespace character.
fn has_non_html_ws(source: &str, bom: Offset, span: ByteSpan) -> Flag {
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let start = usize::try_from(u32::from(span.start))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let end = usize::try_from(u32::from(span.end))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    if source.get(start..end).is_some_and(|slice| {
        slice
            .bytes()
            .any(|byte| !matches!(byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' '))
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Build the exact `KindMask` of lexical token kinds present in `tokens`.
pub(in super::super) fn collect_token_kinds(tokens: &TokenBuffer) -> KindMask {
    let mut mask = KindMask::EMPTY;
    for &packed in &tokens.meta {
        let (kind, _) = TokenBuffer::unpack_meta(packed);
        mask.extend([syntax_types::kind_bits(Kind::Token(kind))]);
    }
    mask
}

/// Collect direct lexical tokens owned by `node` (excluding tokens inside direct non-attribute children).
pub(in super::super) fn direct_tokens(
    node: HtmlNode<'_>,
    tokens: &TokenBuffer,
    bom: Offset,
    source_len: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let owner_span = schemas::node_span(node, bom, source_len);
    if owner_span.start >= owner_span.end {
        return;
    }
    let mut child_spans = Vec::new();
    collect_owned_child_spans(node, bom, &mut child_spans);
    let merged = merge_sorted_spans(child_spans);

    // Emit tokens only in the disjoint gaps not covered by any direct child production.
    let mut cursor = owner_span.start;
    for hole in &merged {
        if hole.end <= cursor {
            continue;
        }
        if hole.start >= owner_span.end {
            break;
        }
        if hole.start > cursor {
            emit_tokens_in_gap(
                tokens,
                ByteSpan {
                    start: cursor,
                    end: hole.start.min(owner_span.end),
                },
                selection,
                out,
            );
        }
        cursor = cursor.max(hole.end);
    }
    if cursor < owner_span.end {
        emit_tokens_in_gap(
            tokens,
            ByteSpan {
                start: cursor,
                end: owner_span.end,
            },
            selection,
            out,
        );
    }
}

/// Sort and coalesce overlapping or adjacent child spans into minimal disjoint intervals.
fn merge_sorted_spans(mut spans: Vec<ByteSpan>) -> Vec<ByteSpan> {
    if spans.len() <= 1_usize {
        return spans;
    }
    spans.sort_unstable_by_key(|span| (span.start, span.end));
    let mut merged: Vec<ByteSpan> = Vec::with_capacity(spans.len());
    for span in spans {
        if let Some(last) = merged.last_mut()
            && span.start <= last.end
        {
            last.end = last.end.max(span.end);
        } else {
            merged.push(span);
        }
    }
    merged
}

/// Unpack one flat `SoA` token entry and push it into `out` when accepted by `selection`.
#[inline]
fn push_matching_token(
    span: ByteSpan,
    packed: u8,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let (tok_kind, significance) = TokenBuffer::unpack_meta(packed);
    let kind = syntax_types::kind_bits(Kind::Token(tok_kind));
    let include = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => {
            if significance == TokenSignificance::Significant {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        TokenSelection::Only(mask) => mask[kind],
    };
    if include == Flag::Raised {
        out.push(SyntaxToken {
            kind,
            field: FieldCode::NO_FIELD,
            span,
            significance,
        });
    }
}

/// Binary-search and append all tokens contained in `span` matching `selection` in `O(log T + k)`.
pub(in super::super) fn span_tokens(
    tokens: &TokenBuffer,
    span: ByteSpan,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    if span.start >= span.end {
        return;
    }
    emit_tokens_in_gap(tokens, span, selection, out);
}

/// Append all tokens in `tokens` matching `selection` in `O(T)` without walking the DOM.
pub(in super::super) fn file_tokens(
    tokens: &TokenBuffer,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    for (&span, &packed) in tokens.spans.iter().zip(&tokens.meta) {
        push_matching_token(span, packed, selection, out);
    }
}

/// Binary-search and append tokens completely contained within `gap` matching `selection`.
fn emit_tokens_in_gap(
    tokens: &TokenBuffer,
    gap: ByteSpan,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let first_idx = tokens.spans.partition_point(|span| span.end <= gap.start);
    let spans = tokens.spans.get(first_idx..).unwrap_or_default();
    let metas = tokens.meta.get(first_idx..).unwrap_or_default();
    for (&span, &packed) in spans.iter().zip(metas) {
        if span.start >= gap.end {
            break;
        }
        if span.start < gap.start || span.end > gap.end {
            continue;
        }
        push_matching_token(span, packed, selection, out);
    }
}

/// Collect spans of direct non-attribute child productions, recursing through implied zero-span nodes.
fn collect_owned_child_spans(node: HtmlNode<'_>, bom: Offset, out: &mut Vec<ByteSpan>) {
    let mut pending: Vec<&Child> = match node.inner {
        HtmlInner::Document(doc) => doc.children.iter().collect(),
        HtmlInner::Element(elem) => {
            let mut list: Vec<&Child> = elem.children.iter().collect();
            if let Some(frag) = elem.content.as_ref() {
                let frag_span = schemas::span_to_byte_span(frag.span, bom);
                if frag_span.start < frag_span.end {
                    out.push(frag_span);
                } else {
                    list.extend(frag.children.iter());
                }
            }
            list
        }
        HtmlInner::DocumentFragment(frag) => frag.children.iter().collect(),
        HtmlInner::DocumentType(_)
        | HtmlInner::Attribute(_)
        | HtmlInner::Text(_)
        | HtmlInner::Comment(_) => return,
    };
    while let Some(child) = pending.pop() {
        match child {
            Child::Element(elem) => {
                let span = schemas::span_to_byte_span(elem.span, bom);
                if span.start < span.end {
                    out.push(span);
                } else {
                    pending.extend(elem.children.iter());
                    if let Some(frag) = elem.content.as_ref() {
                        pending.extend(frag.children.iter());
                    }
                }
            }
            Child::DocumentType(doctype) => {
                let span = schemas::span_to_byte_span(doctype.span, bom);
                if span.start < span.end {
                    out.push(span);
                }
            }
            Child::Text(text) => {
                let span = schemas::span_to_byte_span(text.span, bom);
                if span.start < span.end {
                    out.push(span);
                }
            }
            Child::Comment(comment) => {
                let span = schemas::span_to_byte_span(comment.span, bom);
                if span.start < span.end {
                    out.push(span);
                }
            }
        }
    }
}

/// Lazily collect all HTML comments from the parsed DOM in byte order.
pub(in super::super) fn collect_comments(
    document: &Document,
    source: SourceText<'_>,
    bom: Offset,
) -> Box<[RawComment]> {
    let mut out = Vec::new();
    let mut stack: Vec<&Child> = document.children.iter().rev().collect();
    while let Some(child) = stack.pop() {
        match child {
            Child::Comment(comment) => {
                let span = schemas::span_to_byte_span(comment.span, bom);
                if span.start < span.end {
                    out.push(raw_comment(span, source, bom));
                }
            }
            Child::Element(elem) => {
                if let Some(frag) = elem.content.as_ref() {
                    stack.extend(frag.children.iter().rev());
                }
                stack.extend(elem.children.iter().rev());
            }
            Child::DocumentType(_) | Child::Text(_) => {}
        }
    }
    out.sort_unstable_by_key(|comment| (comment.span.start, comment.span.end));
    out.into_boxed_slice()
}

/// Compute exact delimiter-stripped comment body span for one HTML comment node.
fn raw_comment(span: ByteSpan, source: SourceText<'_>, bom: Offset) -> RawComment {
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let start_local = usize::try_from(u32::from(span.start))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let end_local = usize::try_from(u32::from(span.end))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let raw = source.0.get(start_local..end_local).unwrap_or_default();
    let prefix_len: u32 = if raw.starts_with("<!--") {
        4_u32
    } else if raw.starts_with("<!") {
        2_u32
    } else {
        0_u32
    };
    let prefix_usize = usize::try_from(prefix_len).unwrap_or(0_usize);
    let suffix_len: u32 = if raw.len() >= prefix_usize + 3_usize && raw.ends_with("-->") {
        3_u32
    } else {
        u32::from(raw.len() > prefix_usize && raw.ends_with('>'))
    };
    let body_start = Offset::from(
        u32::from(span.start)
            .saturating_add(prefix_len)
            .min(u32::from(span.end)),
    );
    let body_end = Offset::from(
        u32::from(span.end)
            .saturating_sub(suffix_len)
            .max(u32::from(body_start)),
    );
    RawComment {
        span,
        body: ByteSpan {
            start: body_start,
            end: body_end,
        },
    }
}
