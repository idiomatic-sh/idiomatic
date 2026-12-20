//! CSS token pairing and decoding of plain and functional URL tokens.
use super::interface::TokensServicePort;
use super::types::{MirrorToken, Token, UrlRowCandidate};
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
    fn mirror(&self, token: Token) -> MirrorToken {
        match token {
            Token::Function | Token::LeftParenthesis => {
                MirrorToken::Closing(Token::RightParenthesis)
            }
            Token::LeftSquare => MirrorToken::Closing(Token::RightSquare),
            Token::LeftCurly => MirrorToken::Closing(Token::RightCurly),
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
            | Token::RightCurly => MirrorToken::Unpaired,
        }
    }

    fn emit_url_rows(
        &self,
        candidates: impl Iterator<Item = UrlRowCandidate>,
    ) -> impl Iterator<Item = ReferenceRow> {
        let point = PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(emit_url_rows)
        ));
        let rows = candidates.filter_map(|candidate| match candidate {
            UrlRowCandidate::Row(row) => Some(row),
            UrlRowCandidate::Skip => None,
        });
        self.instruments.measure_pulls(point, rows)
    }
}
