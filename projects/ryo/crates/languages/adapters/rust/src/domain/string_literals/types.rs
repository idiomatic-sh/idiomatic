//! Nominal lookup outcomes for Rust string literal tokens.

use ryo_language::Position;

/// Result of locating a readable string literal token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StringToken {
    /// Found at this token position.
    Token(Position),
    /// No readable string token at this element.
    Absent,
}

impl From<Option<Position>> for StringToken {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Token(position),
            None => Self::Absent,
        }
    }
}

impl From<StringToken> for Option<Position> {
    fn from(value: StringToken) -> Self {
        match value {
            StringToken::Token(position) => Some(position),
            StringToken::Absent => None,
        }
    }
}
