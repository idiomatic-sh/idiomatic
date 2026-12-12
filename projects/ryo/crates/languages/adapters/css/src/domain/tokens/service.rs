//! CSS token pairing and decoding of plain and functional URL tokens.

use super::types::Token;
use super::types::UrlBatch;
use ryo_language::{Instruments, NameText, PointName, Position};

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

/// Emit decoded URL rows for both token forms in one file batch.
/// The measurement includes the emission callback for every decoded candidate.
pub(crate) fn emit_url_rows<'a>(
    batch: &UrlBatch<'_, impl Instruments>,
    child: impl Fn(Position, Token) -> Option<Position>,
    decoded: impl Fn(Position) -> Option<NameText<'a>>,
    mut emit: impl FnMut(Position, NameText<'a>),
) {
    let UrlBatch {
        instruments,
        plain,
        functions,
    } = *batch;
    let mark = instruments.enter(PointName::from(concat!(
        module_path!(),
        stringify!(::),
        stringify!(emit_url_rows)
    )));
    for &at in plain {
        if let Some(target) = decoded(at) {
            emit(at, target);
        }
    }
    for &at in functions {
        if let Some(token) = child(at, Token::Function)
            && let Some(target) = decoded(token)
        {
            emit(at, target);
        }
    }
    instruments.leave(mark, &[]);
}
