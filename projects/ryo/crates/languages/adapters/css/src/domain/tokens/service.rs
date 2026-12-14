//! CSS token pairing and decoding of plain and functional URL tokens.

use super::types::Token;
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

/// Executes one streamed batch with the enclosing worker's recorder.
pub(crate) struct UrlBatch<'a, I, C, R> {
    /// Worker recorder for this batch.
    instruments: &'a I,
    /// Decoded candidates in syntax order.
    candidates: C,
    /// Destination for complete rows.
    rows: &'a mut R,
}

impl<'a, I: Instruments, C: Iterator<Item = Option<ReferenceRow>>, R: Rows<ReferenceRow>>
    UrlBatch<'a, I, C, R>
{
    /// Bind the row stream to the selected recorder and output.
    pub(crate) const fn new(instruments: &'a I, candidates: C, rows: &'a mut R) -> Self {
        Self {
            instruments,
            candidates,
            rows,
        }
    }

    /// Measure traversal and emission together, skipping undecodable candidates.
    pub(crate) fn emit_url_rows(self) {
        let mark = self
            .instruments
            .enter(PointName::from(concat!(module_path!(), "::emit_url_rows")));
        for row in self.candidates.flatten() {
            self.rows.write(row);
        }
        self.instruments.leave(mark, &[]);
    }
}
