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

/// Construct the single canonical HTML5 `Lexer` over `source`.
fn make_lexer(source: SourceText<'_>) -> Lexer<'_, StringInput<'_>> {
    let len_u32 = u32::try_from(source.0.len()).unwrap_or(u32::MAX);
    let input = StringInput::new(
        source.0,
        BytePos(1_u32),
        BytePos(len_u32.saturating_add(1_u32)),
    );
    Lexer::new(input)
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

/// Stateful HTML5 lexer wrapper that advances rawtext/rcdata/script states.
struct HtmlLexer<'a>(Lexer<'a, StringInput<'a>>);

impl<'a> HtmlLexer<'a> {
    /// Construct the single canonical HTML5 `HtmlLexer` over `source`.
    fn new(source: SourceText<'a>) -> Self {
        Self(make_lexer(source))
    }

    /// Advance the lexer's rawtext/rcdata/script state after a non-self-closing start tag.
    #[inline]
    fn update_state(&mut self, token: &NativeToken) {
        if let NativeToken::StartTag {
            tag_name,
            is_self_closing: false,
            ..
        } = token
        {
            match tag_name.as_ref() {
                "title" | "textarea" => {
                    self.0.set_last_start_tag_name(tag_name);
                    self.0.set_input_state(State::Rcdata);
                }
                "style" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript" => {
                    self.0.set_last_start_tag_name(tag_name);
                    self.0.set_input_state(State::Rawtext);
                }
                "script" => {
                    self.0.set_last_start_tag_name(tag_name);
                    self.0.set_input_state(State::ScriptData);
                }
                "plaintext" => {
                    self.0.set_input_state(State::PlainText);
                }
                _ => {}
            }
        }
    }
}

/// Zero-allocation lexical scan computing the exact `KindMask` of present HTML token kinds.
pub(in super::super) fn scan_token_kinds(source: SourceText<'_>) -> KindMask {
    const ALL_PRESENT_BITS: u8 = 0b1_1111_u8;
    let mut mask = KindMask::EMPTY;
    let mut seen_bits = 0_u8;
    let mut lexer = HtmlLexer::new(source);
    while let Some(token) = lexer.0.next() {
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
        lexer.update_state(&token.token);
    }
    mask
}

/// Tokenize `source` with `swc_html_parser::lexer::Lexer` and record coalesced tokens into `tokens`.
pub(in super::super) fn scan_tokens(source: SourceText<'_>, bom: Offset, tokens: &mut TokenBuffer) {
    let mut lexer = HtmlLexer::new(source);
    while let Some(token) = lexer.0.next() {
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
        lexer.update_state(&token.token);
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
    let Some(slice) = source.get(start..end) else {
        return Flag::Lowered;
    };
    for &byte in slice.as_bytes() {
        if !matches!(byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' ') {
            return Flag::Raised;
        }
    }
    Flag::Lowered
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

/// Stateful token emitter writing filtered tokens from a `TokenBuffer` into an output buffer.
struct TokenEmitter<'a> {
    /// Flat token buffer for the parsed document.
    tokens: &'a TokenBuffer,
    /// Selection filter controlling which tokens are emitted.
    selection: TokenSelection,
    /// Destination token sink.
    out: &'a mut Vec<SyntaxToken>,
}

impl TokenEmitter<'_> {
    /// Unpack one flat `SoA` token entry and push it into `self.out` when accepted by `self.selection`.
    #[inline]
    fn push_matching(&mut self, span: ByteSpan, packed: u8) {
        let (tok_kind, significance) = TokenBuffer::unpack_meta(packed);
        let kind = syntax_types::kind_bits(Kind::Token(tok_kind));
        let include = match self.selection {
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
            self.out.push(SyntaxToken {
                kind,
                field: FieldCode::NO_FIELD,
                span,
                significance,
            });
        }
    }

    /// Binary-search and append tokens completely contained within `gap` matching `self.selection`.
    fn emit_in_gap(&mut self, gap: ByteSpan) {
        let first_idx = self
            .tokens
            .spans
            .partition_point(|span| span.end <= gap.start);
        let (Some(spans), Some(metas)) = (
            self.tokens.spans.get(first_idx..),
            self.tokens.meta.get(first_idx..),
        ) else {
            return;
        };
        for (&span, &packed) in spans.iter().zip(metas) {
            if span.start >= gap.end {
                break;
            }
            if span.start < gap.start || span.end > gap.end {
                continue;
            }
            self.push_matching(span, packed);
        }
    }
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
    let child_spans = collect_owned_child_spans(node, bom);
    let merged = merge_sorted_spans(child_spans);
    let mut emitter = TokenEmitter {
        tokens,
        selection,
        out,
    };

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
            emitter.emit_in_gap(ByteSpan {
                start: cursor,
                end: hole.start.min(owner_span.end),
            });
        }
        cursor = cursor.max(hole.end);
    }
    if cursor < owner_span.end {
        emitter.emit_in_gap(ByteSpan {
            start: cursor,
            end: owner_span.end,
        });
    }
}

/// Sort and coalesce overlapping or adjacent child spans in place into minimal disjoint intervals.
fn merge_sorted_spans(mut spans: Vec<ByteSpan>) -> Vec<ByteSpan> {
    if spans.len() <= 1_usize {
        return spans;
    }
    spans.sort_unstable_by_key(|span| (span.start, span.end));
    let mut write_idx = 0_usize;
    for read_idx in 1_usize..spans.len() {
        let Some(&span) = spans.get(read_idx) else {
            break;
        };
        let Some(last) = spans.get_mut(write_idx) else {
            break;
        };
        if span.start <= last.end {
            last.end = last.end.max(span.end);
        } else {
            write_idx += 1_usize;
            if let Some(slot) = spans.get_mut(write_idx) {
                *slot = span;
            }
        }
    }
    spans.truncate(write_idx + 1_usize);
    spans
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
    let mut emitter = TokenEmitter {
        tokens,
        selection,
        out,
    };
    emitter.emit_in_gap(span);
}

/// Append all tokens in `tokens` matching `selection` in `O(T)` without walking the DOM.
pub(in super::super) fn file_tokens(
    tokens: &TokenBuffer,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let mut emitter = TokenEmitter {
        tokens,
        selection,
        out,
    };
    for (&span, &packed) in tokens.spans.iter().zip(&tokens.meta) {
        emitter.push_matching(span, packed);
    }
}

/// Collect spans of direct non-attribute child productions, recursing through implied zero-span nodes.
fn collect_owned_child_spans(node: HtmlNode<'_>, bom: Offset) -> Vec<ByteSpan> {
    let mut out = Vec::with_capacity(8_usize);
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
        | HtmlInner::Comment(_) => return out,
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
    out
}

/// Lazily collect all HTML comments from the parsed DOM in byte order.
pub(in super::super) fn collect_comments(
    document: &Document,
    source: SourceText<'_>,
    bom: Offset,
) -> Box<[RawComment]> {
    let mut out = Vec::with_capacity(8_usize);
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
    let mut raw = "";
    if let Some(slice) = source.0.get(start_local..end_local) {
        raw = slice;
    }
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
