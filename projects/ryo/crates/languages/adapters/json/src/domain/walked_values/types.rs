//! The types of the `walked_values` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::Position;
use ryo_language::ValueKind;

/// Whether a JSON syntax element represents a value and, if so, its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElementValueKind {
    /// Element is a JSON value of this kind.
    Value(ValueKind),
    /// Element is structural punctuation, trivia, or a container wrapper rather than a value.
    NotValue,
}

/// The value child of a JSON object member, if present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemberValue {
    /// Member has a value child at this tree position.
    Present(Position),
    /// Member is incomplete and has no value child.
    Absent,
}
