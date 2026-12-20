//! The types of the `string_token` concept: plain data with no inherent impl.

use ryo_language::Position;

/// Result of locating the `Token::String` child of a `BasicLit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FoundStringToken {
    /// Position of the string literal token child.
    Present(Position),
    /// The node does not hold a `Token::String` child.
    Absent,
}

impl From<Option<Position>> for FoundStringToken {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Present(position),
            None => Self::Absent,
        }
    }
}

impl From<FoundStringToken> for Option<Position> {
    fn from(value: FoundStringToken) -> Self {
        match value {
            FoundStringToken::Present(position) => Some(position),
            FoundStringToken::Absent => None,
        }
    }
}
