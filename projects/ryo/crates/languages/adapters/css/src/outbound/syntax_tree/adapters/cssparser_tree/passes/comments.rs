//! Lazy raw comment extraction and CSS logical-line continuation resolution.

use super::super::constants::{COMMENT_CLOSE, COMMENT_OPEN};
use super::super::schemas;
use super::super::types::{CssSource, SourcePos};
use cssparser::{ParseError, Parser, Token};
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{ByteSpan, Flag, Offset};

/// Collect every CSS `/* ... */` comment in byte order using `cssparser::Parser`.
pub(in super::super) fn collect_comments(source: CssSource<'_>, bom: Offset) -> Box<[RawComment]> {
    let mut out = Vec::new();
    let mut parser = Parser::new(source.0);
    scan_comments(&mut parser, source, bom, &mut out);
    out.into_boxed_slice()
}

/// Recursively scan `parser` and any nested blocks for `Token::Comment` tokens.
fn scan_comments(
    parser: &mut Parser<'_>,
    source: CssSource<'_>,
    bom: Offset,
    out: &mut Vec<RawComment>,
) {
    loop {
        let start = schemas::parser_pos(parser);
        let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
            break;
        };
        let end = schemas::parser_pos(parser);
        match &token {
            Token::Comment(_) => {
                out.push(make_raw_comment(source, bom, start, end));
            }
            Token::Function(_)
            | Token::ParenthesisBlock
            | Token::SquareBracketBlock
            | Token::CurlyBracketBlock => {
                let nested: Result<(), ParseError<()>> = parser.parse_nested_block(|inner| {
                    scan_comments(inner, source, bom, out);
                    Ok(())
                });
                match nested {
                    Ok(()) | Err(_) => {}
                }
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
            | Token::WhiteSpace(_)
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
            | Token::CloseCurlyBracket => {}
        }
    }
}

/// Build one `RawComment` with exact outer `/* ... */` span and trimmed interior body span.
fn make_raw_comment(
    source: CssSource<'_>,
    bom: Offset,
    start: SourcePos,
    end: SourcePos,
) -> RawComment {
    let span = ByteSpan {
        start: schemas::file_offset(bom, start),
        end: schemas::file_offset(bom, end),
    };
    let raw = source.0.get(start.0..end.0).unwrap_or_default();
    let mut inner_start = start.0;
    let mut inner_end = end.0;
    if raw.starts_with(COMMENT_OPEN) {
        inner_start = inner_start.saturating_add(COMMENT_OPEN.len());
    }
    if inner_end >= inner_start.saturating_add(COMMENT_CLOSE.len()) && raw.ends_with(COMMENT_CLOSE)
    {
        inner_end = inner_end.saturating_sub(COMMENT_CLOSE.len());
    }
    let inner = source.0.get(inner_start..inner_end).unwrap_or_default();
    let leading = inner.len() - inner.trim_start().len();
    let trailing = inner.len() - inner.trim_end().len();
    let body_start = inner_start.saturating_add(leading).min(inner_end);
    let body_end = inner_end.saturating_sub(trailing).max(body_start);
    let body = ByteSpan {
        start: schemas::file_offset(bom, SourcePos(body_start)),
        end: schemas::file_offset(bom, SourcePos(body_end)),
    };
    RawComment { span, body }
}

/// Resolve the logical-line end offset for CSS constructs starting at `offset`.
///
/// Follows explicit backslash-newline continuations (`\<LF>` / `\<CRLF>` / `\<CR>`) so trailing
/// line-end comments on a continued string still align with the construct's logical line.
pub(in super::super) fn logical_line_end(
    source: CssSource<'_>,
    bom: Offset,
    offset: Offset,
) -> Offset {
    let bom_shift = usize::try_from(u32::from(bom)).unwrap_or(0);
    let bytes = source.0.as_bytes();
    let mut cursor = usize::try_from(u32::from(offset))
        .unwrap_or(0)
        .saturating_sub(bom_shift);
    if cursor >= bytes.len() {
        return offset;
    }
    let mut continued = Flag::Lowered;
    loop {
        while bytes
            .get(cursor)
            .is_some_and(|&ch| ch != b'\n' && ch != b'\r')
        {
            cursor += 1;
        }
        let has_backslash = cursor
            .checked_sub(1)
            .and_then(|prev| bytes.get(prev))
            .is_some_and(|&ch| ch == b'\\');
        if !has_backslash || cursor >= bytes.len() {
            break;
        }
        continued = Flag::Raised;
        if bytes.get(cursor) == Some(&b'\r') && bytes.get(cursor + 1) == Some(&b'\n') {
            cursor += 2;
        } else {
            cursor += 1;
        }
    }
    if continued == Flag::Raised {
        schemas::file_offset(bom, SourcePos(cursor))
    } else {
        offset
    }
}
