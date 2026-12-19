//! CSS token pairing and decoding of plain and functional URL tokens.
use super::interface::TokensServicePort;
use super::types::Token;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::ReferenceRow;

/// A worker's CSS tokens vocabulary.
#[derive(Clone)]
pub(super) struct TokensService<I> {
    /// Recorder shared with the parser and target readers.
    instruments: I,
}
impl<I: Instruments> TokensService<I> {
    /// Retain the worker recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> TokensServicePort for TokensService<I> {
    fn mirror(&self, token: Token) -> Option<Token> {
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

    fn emit_url_rows(
        &self,
        candidates: impl Iterator<Item = Option<ReferenceRow>>,
    ) -> impl Iterator<Item = ReferenceRow> {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(emit_url_rows)
        ));
        let rows = candidates.flatten();
        self.instruments.measure_pulls(point, rows)
    }
}
