//! What the parser gives, which the adapter does not control, and its conversion into the language's kinds: the one declaration of
//! how each of the library's tokens is a kind of the language's trees, which text of it the library decoded, and what it says of an
//! error.

use super::constants::{
    BAD_STRING, BAD_URL, IMPORT, REFUSED, RULE_BODIES, UNMATCHED_BRACE, UNMATCHED_BRACKET,
    UNMATCHED_PARENTHESIS, URL,
};
use super::types::{
    Body, Contents, CssText, DiagnosticSpan, Met, ParseDiagnostic, Pieces, Recovered, RecoveryList,
};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{TextBuffer, TextIndex, TextRange};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token as Lexeme;
use cssparser::{Delimiter, ParseError, ParseErrorKind, Parser, Token};
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::ReportText;
use ryo_language::TableOrdinal;
use std::fmt::Write as _;

/// A token of the library.
pub(super) struct TokenSchema<'a, 'i>(pub &'a Token<'i>);

impl From<TokenSchema<'_, '_>> for Kind {
    fn from(schema: TokenSchema<'_, '_>) -> Self {
        Self::Token(match schema.0 {
            Token::Ident(_) => Lexeme::Ident,
            Token::AtKeyword(_) => Lexeme::AtKeyword,
            Token::Hash(_) | Token::IDHash(_) => Lexeme::Hash,
            Token::QuotedString(_) => Lexeme::String,
            Token::UnquotedUrl(_) => Lexeme::Url,
            // The standard has no token for `~=`, `|=`, `^=`, `$=` and `*=`: each is two delim-tokens (`pieces`).
            Token::Delim(_)
            | Token::IncludeMatch
            | Token::DashMatch
            | Token::PrefixMatch
            | Token::SuffixMatch
            | Token::SubstringMatch => Lexeme::Delim,
            Token::Number { .. } => Lexeme::Number,
            Token::Percentage { .. } => Lexeme::Percentage,
            Token::Dimension { .. } => Lexeme::Dimension,
            Token::WhiteSpace(_) => Lexeme::Whitespace,
            // The standard's tokenizer consumes a comment and outputs no token: the tree keeps it as an extra.
            Token::Comment(_) => return Self::Extra(Extra::Comment),
            Token::Colon => Lexeme::Colon,
            Token::Semicolon => Lexeme::Semicolon,
            Token::Comma => Lexeme::Comma,
            Token::CDO => Lexeme::Cdo,
            Token::CDC => Lexeme::Cdc,
            Token::Function(_) => Lexeme::Function,
            Token::ParenthesisBlock => Lexeme::LeftParenthesis,
            Token::SquareBracketBlock => Lexeme::LeftSquare,
            Token::CurlyBracketBlock => Lexeme::LeftCurly,
            Token::BadUrl(_) => Lexeme::BadUrl,
            Token::BadString(_) => Lexeme::BadString,
            Token::CloseParenthesis => Lexeme::RightParenthesis,
            Token::CloseSquareBracket => Lexeme::RightSquare,
            Token::CloseCurlyBracket => Lexeme::RightCurly,
        })
    }
}

/// How many of the standard's tokens a token of the library is: one, or the two delim-tokens of an attribute matcher.
pub(super) const fn pieces(token: &Token<'_>) -> Pieces {
    match token {
        Token::IncludeMatch
        | Token::DashMatch
        | Token::PrefixMatch
        | Token::SuffixMatch
        | Token::SubstringMatch => Pieces::TwoDelims,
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
        | Token::CDO
        | Token::CDC
        | Token::Function(_)
        | Token::ParenthesisBlock
        | Token::SquareBracketBlock
        | Token::CurlyBracketBlock
        | Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => Pieces::Whole,
    }
}

/// The language's kind for a token of the library.
pub(super) fn token_kind(token: &Token<'_>) -> Kind {
    Kind::from(TokenSchema(token))
}

/// The text the library decoded from a token that the readers read it of, its escapes resolved: a string without its quotes, a
/// comment without its `/*` and `*/`; nothing for any other token (a url's is the target the adapter resolves it to).
pub(super) fn decoded_text<'a>(token: &'a Token<'_>) -> Option<NameText<'a>> {
    match token {
        Token::QuotedString(text) => Some(NameText::from(text.as_ref())),
        Token::Comment(text) => Some(NameText::from(*text)),
        Token::Ident(_)
        | Token::AtKeyword(_)
        | Token::Function(_)
        | Token::UnquotedUrl(_)
        | Token::Hash(_)
        | Token::IDHash(_)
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
        | Token::ParenthesisBlock
        | Token::SquareBracketBlock
        | Token::CurlyBracketBlock
        | Token::BadUrl(_)
        | Token::BadString(_)
        | Token::CloseParenthesis
        | Token::CloseSquareBracket
        | Token::CloseCurlyBracket => None,
    }
}

/// What the adapter makes of a token the parser gives as it walks a run: the node a function or a simple block opens, what the
/// language says of a token the library calls a parse error (`Token::is_parse_error`), white space, or content.
pub(super) fn met(token: &Token<'_>) -> Met {
    match token {
        Token::WhiteSpace(_) | Token::Comment(_) => Met::Trivia,
        Token::Function(_) => Met::Opens(Node::Function),
        Token::ParenthesisBlock | Token::SquareBracketBlock | Token::CurlyBracketBlock => {
            Met::Opens(Node::SimpleBlock)
        }
        Token::BadUrl(_) => Met::Broken(ReportText::from(BAD_URL)),
        Token::BadString(_) => Met::Broken(ReportText::from(BAD_STRING)),
        Token::CloseParenthesis => Met::Broken(ReportText::from(UNMATCHED_PARENTHESIS)),
        Token::CloseSquareBracket => Met::Broken(ReportText::from(UNMATCHED_BRACKET)),
        Token::CloseCurlyBracket => Met::Broken(ReportText::from(UNMATCHED_BRACE)),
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
        | Token::CDC => Met::Content,
    }
}

/// Appends what the library says of an error of its rule parsers into `text` and returns the written range.
pub(super) fn append_error_message(kind: &ParseErrorKind<()>, text: &mut TextBuffer) -> TextRange {
    let start = TextIndex(text.0.len());
    match kind {
        ParseErrorKind::Basic(basic) => {
            if write!(text.0, "{basic}").is_err() {
                text.0.truncate(start.0);
                text.0.push_str(REFUSED);
            }
        }
        ParseErrorKind::Custom(()) => text.0.push_str(REFUSED),
    }
    TextRange {
        start,
        end: TextIndex(text.0.len()),
    }
}

/// Formats a recovered `cssparser` rule or declaration error into `error_text` and returns its diagnostic record.
pub(super) fn recovered_diagnostic(
    error: &ParseError<()>,
    window: CssText<'_>,
    before: TextIndex,
    slice: Recovered<'_>,
    list: RecoveryList,
    error_text: &mut TextBuffer,
) -> ParseDiagnostic {
    let message = append_error_message(&error.kind, error_text);
    let start = recovered_start(window, before, slice, list);
    ParseDiagnostic::Error {
        message,
        start,
        end: TextIndex(start.0 + slice.0.len()),
    }
}

/// Resolves one recorded `ParseDiagnostic` into its file byte span and message text.
pub(super) fn diagnostic_span(
    base: TextIndex,
    error_text: &TextBuffer,
    diagnostic: ParseDiagnostic,
) -> DiagnosticSpan<'_> {
    match diagnostic {
        ParseDiagnostic::Static {
            message,
            start,
            end,
        } => DiagnosticSpan {
            from: offset(base, start),
            to: offset(base, end),
            message: NameText::from(<&str>::from(message)),
        },
        ParseDiagnostic::Error {
            message,
            start,
            end,
        } => DiagnosticSpan {
            from: offset(base, start),
            to: offset(base, end),
            message: NameText::from(text_slice(error_text, message)),
        },
    }
}

/// Returns the substring in `text` covered by `range`, or empty if out of bounds.
fn text_slice(text: &TextBuffer, range: TextRange) -> &str {
    text.0.get(range.start.0..range.end.0).unwrap_or_default()
}

/// The offset in the file of a place of the readable stylesheet slice.
pub(super) fn offset(base: TextIndex, at: TextIndex) -> Offset {
    Offset::from(TableOrdinal::from_index(base.0 + at.0).0)
}

/// Where the parser is, in bytes from the start of its text.
pub(super) fn place(input: &Parser<'_>) -> TextIndex {
    TextIndex(input.position().byte_index())
}

/// Whether the value `input` holds has a `{}` block at its top beside other content.
pub(super) fn contents(input: &mut Parser<'_>) -> Contents {
    let mut block = false;
    let mut content = 0_usize;
    while let Ok(token) = input.next() {
        block |= matches!(token, Token::CurlyBracketBlock);
        content += 1;
    }
    if block && content > 1 {
        Contents::HoldsBlock
    } else {
        Contents::Plain
    }
}

/// What the body of the at-rule `name` holds: rules for an at-rule CSS defines so, with or without a vendor prefix (`-webkit-`).
pub(super) fn body_of(name: NameText<'_>) -> Body {
    let raw: &str = name.into();
    let unprefixed = raw
        .strip_prefix('-')
        .and_then(|rest| rest.split_once('-'))
        .map_or(raw, |(_, rest)| rest);
    if RULE_BODIES
        .iter()
        .any(|each| each.eq_ignore_ascii_case(unprefixed))
    {
        Body::Rules
    } else {
        Body::Components
    }
}

/// Read a written URL or import without consuming the following parser input.
pub(super) fn target<'a>(
    parser: &mut Parser<'_>,
    token: &'a Token<'_>,
    text: &'a mut TextBuffer,
) -> Option<NameText<'a>> {
    if let Token::UnquotedUrl(url) = token {
        return Some(NameText::from(url.as_ref()));
    }
    if let Token::Function(name) = token
        && name.eq_ignore_ascii_case(URL)
    {
        let state = parser.state();
        let found = parser.parse_nested_block(|inner| {
            let url = inner.expect_string()?;
            text.0.clear();
            text.0.push_str(url.as_ref());
            Ok::<_, ParseError<()>>(())
        });
        parser.reset(&state);
        // A malformed URL has no resolved import target.
        if found.is_err() {
            return None;
        }
    } else if let Token::AtKeyword(name) = token
        && name.eq_ignore_ascii_case(IMPORT)
    {
        let state = parser.state();
        let found = parser.expect_url_or_string();
        parser.reset(&state);
        text.0.clear();
        let Ok(target) = found else {
            return None;
        };
        text.0.push_str(target.as_ref());
    } else {
        return None;
    }
    Some(NameText::from(text.0.as_str()))
}

/// Advances `scan` past leading whitespace, comments, CDO (`<!--`), and CDC (`-->`).
fn skip_sheet_trivia(scan: &mut Parser<'_>) {
    loop {
        let state = scan.state();
        if !matches!(
            scan.next_including_whitespace_and_comments(),
            Ok(Token::WhiteSpace(..) | Token::Comment(..) | Token::CDO | Token::CDC)
        ) {
            scan.reset(&state);
            return;
        }
    }
}

/// Where the at-keyword that ends at `at` starts: the last token before it.
pub(super) fn keyword_start(text: CssText<'_>, written: TextIndex, at: TextIndex) -> TextIndex {
    let from = written.min(at);
    let mut parser = Parser::new(text.0.get(from.0..at.0).unwrap_or_default());
    let mut start = from;
    loop {
        let before = TextIndex(from.0 + place(&parser).0);
        if parser.next_including_whitespace_and_comments().is_err() {
            return start;
        }
        start = before;
    }
}

/// Locates the exact start offset of a recovered `slice` within `window` (starting at `before`) without pointer arithmetic.
pub(super) fn recovered_start(
    window: CssText<'_>,
    before: TextIndex,
    slice: Recovered<'_>,
    list: RecoveryList,
) -> TextIndex {
    let mut scan = Parser::new(window.0);
    match list {
        RecoveryList::RuleBody => loop {
            scan.skip_whitespace();
            let pos = place(&scan);
            match scan.next_including_whitespace_and_comments() {
                Ok(
                    Token::CloseCurlyBracket
                    | Token::WhiteSpace(..)
                    | Token::Semicolon
                    | Token::Comment(..),
                ) => {}
                Ok(_) | Err(_) => return TextIndex(before.0 + pos.0),
            }
        },
        RecoveryList::Stylesheet => {
            skip_sheet_trivia(&mut scan);
            let pos = place(&scan);
            if window
                .0
                .get(pos.0..)
                .is_some_and(|rest| rest.starts_with(slice.0))
            {
                return TextIndex(before.0 + pos.0);
            }
            let delimiters = Delimiter::Semicolon | Delimiter::CurlyBracketBlock;
            match scan.parse_until_after(delimiters, |_| Ok::<(), ParseError<()>>(())) {
                Ok(()) | Err(_) => {}
            }
            skip_sheet_trivia(&mut scan);
            TextIndex(before.0 + place(&scan).0)
        }
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
