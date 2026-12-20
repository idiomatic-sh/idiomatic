//! Plain data types for `resolutions` with no inherent impl.

use ryo_language::Position;

/// First unqualified identifier child of a `TSTypeReference`, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlainTypeName {
    /// Position of the unqualified identifier node.
    Present(Position),
    /// The node is not a plain unqualified type reference.
    Absent,
}

impl From<Option<Position>> for PlainTypeName {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Present(position),
            None => Self::Absent,
        }
    }
}

impl From<PlainTypeName> for Option<Position> {
    fn from(value: PlainTypeName) -> Self {
        match value {
            PlainTypeName::Present(position) => Some(position),
            PlainTypeName::Absent => None,
        }
    }
}
