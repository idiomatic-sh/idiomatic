//! CSS token pairing and decoding of plain and functional URL tokens.

use super::types::Token;
use super::types::UrlWriter;
use ryo_language::{Instruments, PointName, ReferenceRow, Rows};

/// The mirror of an opening token (§5.3): the `)-token` of a `(-token` or a `function-token`, the `]-token` of a `[-token`, the
/// `}-token` of a `{-token`; nothing for any other token.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) const fn mirror(token: Token) -> Option<Token> {
    match token {
        Token::Function | Token::LeftParenthesis => Some(Token::RightParenthesis),
        Token::LeftSquare => Some(Token::RightSquare),
        Token::LeftCurly => Some(Token::RightCurly),
        Token::Ident
        | Token::AtKeyword
        | Token::Hash
        | Token::String
        | Token::BadString
        | Token::Url
        | Token::BadUrl
        | Token::Delim
        | Token::Number
        | Token::Percentage
        | Token::Dimension
        | Token::UnicodeRange
        | Token::Whitespace
        | Token::Cdo
        | Token::Cdc
        | Token::Colon
        | Token::Semicolon
        | Token::Comma
        | Token::RightSquare
        | Token::RightParenthesis
        | Token::RightCurly => None,
    }
}

impl<I: Instruments> UrlWriter<I> {
    /// Measure traversal and emission together, skipping undecodable candidates.
    pub(in crate::domain) fn emit_url_rows(
        &self,
        candidates: impl Iterator<Item = Option<ReferenceRow>>,
        rows: &mut impl Rows<ReferenceRow>,
    ) {
        let _span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(emit_url_rows)
        )));
        for row in candidates.flatten() {
            rows.write(row);
        }
    }
}
