//! Position-independent canonical CSS expression-key serialization.

use super::super::constants::{IMPORTANT_BANG, IMPORTANT_KEYWORD};
use super::super::schemas;
use super::super::types::{
    CloseDelim, CssNodeRecord, CssSlice, CssSource, FactMiss, ShapeBuffer, SourcePos,
};
use super::facts;
use crate::domain::nodes::types::Node;
use cssparser::{ParseError, Parser, Token};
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
    let mut parser = Parser::new(slice.0);
    let mut shape = ShapeBuffer(String::with_capacity(slice.0.len()));
    if record.kind == Node::Declaration {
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
    }
    append_normalized_tokens(&mut parser, slice, &mut shape);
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

/// Append comment-free, whitespace-normalized tokens from `parser` into `out`.
fn append_normalized_tokens(parser: &mut Parser<'_>, slice: CssSlice<'_>, out: &mut ShapeBuffer) {
    let mut pending_space = PendingSpace::None;
    loop {
        let start = schemas::parser_pos(parser);
        let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
            break;
        };
        let end = schemas::parser_pos(parser);
        match &token {
            Token::WhiteSpace(_) | Token::Comment(_) => {
                if !out.0.is_empty() {
                    pending_space = PendingSpace::Emit;
                }
            }
            Token::Function(_) | Token::ParenthesisBlock => {
                append_nested_block(
                    parser,
                    slice,
                    start,
                    end,
                    CloseDelim(')'),
                    &mut pending_space,
                    out,
                );
            }
            Token::SquareBracketBlock => {
                append_nested_block(
                    parser,
                    slice,
                    start,
                    end,
                    CloseDelim(']'),
                    &mut pending_space,
                    out,
                );
            }
            Token::CurlyBracketBlock => {
                append_nested_block(
                    parser,
                    slice,
                    start,
                    end,
                    CloseDelim('}'),
                    &mut pending_space,
                    out,
                );
            }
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
            | Token::BadString(_)
            | Token::CloseParenthesis
            | Token::CloseSquareBracket
            | Token::CloseCurlyBracket => {
                if pending_space == PendingSpace::Emit {
                    out.0.push(' ');
                    pending_space = PendingSpace::None;
                }
                out.0
                    .push_str(slice.0.get(start.0..end.0).unwrap_or_default());
            }
        }
    }
}

/// Append one nested function or simple block with its closing delimiter into `out`.
fn append_nested_block(
    parser: &mut Parser<'_>,
    slice: CssSlice<'_>,
    start: SourcePos,
    end: SourcePos,
    close_ch: CloseDelim,
    pending_space: &mut PendingSpace,
    out: &mut ShapeBuffer,
) {
    if *pending_space == PendingSpace::Emit {
        out.0.push(' ');
        *pending_space = PendingSpace::None;
    }
    out.0
        .push_str(slice.0.get(start.0..end.0).unwrap_or_default());
    let nested: Result<(), ParseError<()>> = parser.parse_nested_block(|inner| {
        append_normalized_tokens(inner, slice, out);
        Ok(())
    });
    match nested {
        Ok(()) | Err(_) => {}
    }
    out.0.push(close_ch.0);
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
