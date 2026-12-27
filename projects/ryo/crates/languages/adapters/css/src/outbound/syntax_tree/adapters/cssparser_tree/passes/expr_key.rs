//! Position-independent canonical CSS expression-key serialization.

use super::super::constants::{IMPORTANT_BANG, IMPORTANT_KEYWORD};
use super::super::schemas;
use super::super::types::{
    CloseDelim, CssNodeRecord, CssSlice, CssSource, FactMiss, ShapeBuffer, SourcePos,
};
use super::facts;
use crate::domain::nodes::types::Node;
use cssparser::{Parser, Token};
use ryo_language::Offset;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};

/// Whether whitespace or a comment appeared before the next emitted token.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingSpace {
    /// Emit the next token directly with no leading space.
    None,
    /// Emit one space before the next non-trivia token.
    Emit,
}

/// Whether a CSS declaration prefix has already consumed its separating `:`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ColonSeen {
    /// Separating `:` has not been seen yet.
    No,
    /// Separating `:` was consumed.
    Yes,
}

/// Delimiter classification for iterative nested-block tracking.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockDelimiter {
    /// Token opens a nested function or simple block expecting this closing delimiter.
    Open(CloseDelim),
    /// Token is a closing delimiter that may close the innermost open block.
    Close(CloseDelim),
    /// Any other non-trivia token.
    Other,
}

/// Construct one bounded `cssparser::Parser` over a source slice.
#[inline]
fn make_parser(slice: &str) -> Parser<'_> {
    Parser::new(slice)
}

/// Classify a non-trivia token's block-delimiter role.
#[inline]
const fn classify_delimiter(token: &Token<'_>) -> BlockDelimiter {
    match token {
        Token::Function(_) | Token::ParenthesisBlock => BlockDelimiter::Open(CloseDelim(')')),
        Token::SquareBracketBlock => BlockDelimiter::Open(CloseDelim(']')),
        Token::CurlyBracketBlock => BlockDelimiter::Open(CloseDelim('}')),
        Token::CloseParenthesis => BlockDelimiter::Close(CloseDelim(')')),
        Token::CloseSquareBracket => BlockDelimiter::Close(CloseDelim(']')),
        Token::CloseCurlyBracket => BlockDelimiter::Close(CloseDelim('}')),
        Token::Ident(_)
        | Token::AtKeyword(_)
        | Token::Hash(_)
        | Token::IDHash(_)
        | Token::QuotedString(_)
        | Token::UnquotedUrl(_)
        | Token::Delim(_)
        | Token::Number { .. }
        | Token::Percentage { .. }
        | Token::Dimension { .. }
        | Token::WhiteSpace(_)
        | Token::Comment(_)
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch
        | Token::CDO
        | Token::CDC
        | Token::BadUrl(_)
        | Token::BadString(_) => BlockDelimiter::Other,
    }
}

/// Position-independent structural expression key for CSS preludes, declarations, functions, and simple blocks.
pub(super) fn node_expression_key(
    record: &CssNodeRecord,
    source: CssSource<'_>,
    bom: Offset,
) -> Result<SyntaxValue, FactMiss> {
    if !matches!(
        record.kind,
        Node::Prelude | Node::Declaration | Node::Function | Node::SimpleBlock
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let slice = facts::span_slice(source, bom, record.span)?;
    let mut shape = ShapeBuffer(String::with_capacity(slice.0.len()));
    let start_offset = if record.kind == Node::Declaration {
        let mut parser = make_parser(slice.0);
        let mut saw_colon = ColonSeen::No;
        while let Ok(tok) = parser.next_including_whitespace_and_comments() {
            if matches!(tok, Token::Colon) {
                saw_colon = ColonSeen::Yes;
                break;
            }
        }
        if saw_colon == ColonSeen::No {
            return Err(FactMiss::Inapplicable);
        }
        schemas::parser_pos(&parser)
    } else {
        SourcePos(0)
    };
    append_normalized_tokens(slice, start_offset, &mut shape);
    if record.kind == Node::Declaration {
        strip_trailing_important(&mut shape);
    }
    let trimmed = shape.0.trim();
    if trimmed.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: trimmed.into(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Append comment-free, whitespace-normalized tokens from `slice[start_offset..]` into `out`.
fn append_normalized_tokens(slice: CssSlice<'_>, start_offset: SourcePos, out: &mut ShapeBuffer) {
    let mut stack: Vec<CloseDelim> = Vec::new();
    let mut shift = start_offset;
    let mut parser = make_parser(slice.0.get(shift.0..).unwrap_or_default());
    let mut pending_space = PendingSpace::None;
    loop {
        let local_start = schemas::parser_pos(&parser);
        let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
            break;
        };
        let local_end = schemas::parser_pos(&parser);
        let abs_start = SourcePos(shift.0 + local_start.0);
        let abs_end = SourcePos(shift.0 + local_end.0);
        if matches!(token, Token::WhiteSpace(_) | Token::Comment(_)) {
            if !out.0.is_empty() {
                pending_space = PendingSpace::Emit;
            }
            continue;
        }
        match classify_delimiter(&token) {
            BlockDelimiter::Open(close_ch) => {
                if pending_space == PendingSpace::Emit {
                    out.0.push(' ');
                    pending_space = PendingSpace::None;
                }
                out.0
                    .push_str(slice.0.get(abs_start.0..abs_end.0).unwrap_or_default());
                stack.push(close_ch);
                shift = abs_end;
                parser = make_parser(slice.0.get(shift.0..).unwrap_or_default());
            }
            BlockDelimiter::Close(close_ch) if stack.last() == Some(&close_ch) => {
                if let Some(popped) = stack.pop() {
                    pending_space = PendingSpace::None;
                    out.0.push(popped.0);
                }
            }
            BlockDelimiter::Close(_) | BlockDelimiter::Other => {
                if pending_space == PendingSpace::Emit {
                    out.0.push(' ');
                    pending_space = PendingSpace::None;
                }
                out.0
                    .push_str(slice.0.get(abs_start.0..abs_end.0).unwrap_or_default());
            }
        }
    }
    while let Some(close_ch) = stack.pop() {
        out.0.push(close_ch.0);
    }
}

/// Remove a trailing `!important` marker from a normalized declaration value key.
fn strip_trailing_important(shape: &mut ShapeBuffer) {
    let trimmed = shape.0.trim_end();
    let lower_len = IMPORTANT_KEYWORD.len();
    if trimmed.len() >= lower_len {
        let split_at = trimmed.len() - lower_len;
        if let Some(tail) = trimmed.get(split_at..)
            && tail.eq_ignore_ascii_case(IMPORTANT_KEYWORD)
        {
            let before_kw = trimmed.get(..split_at).unwrap_or_default().trim_end();
            if let Some(without_bang) = before_kw.strip_suffix(IMPORTANT_BANG) {
                let new_len = without_bang.trim_end().len();
                shape.0.truncate(new_len);
            }
        }
    }
}
