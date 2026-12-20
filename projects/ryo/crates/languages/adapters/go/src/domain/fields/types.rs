//! The types of the `fields` concept: plain data with no inherent impl.

use ryo_language::Position;

/// Declared type node of a Go field, or absent when no type is present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldType {
    /// Position of the field's declared type node.
    Present(Position),
    /// The field has no declared type node.
    Absent,
}

impl From<Option<Position>> for FieldType {
    fn from(value: Option<Position>) -> Self {
        match value {
            Some(position) => Self::Present(position),
            None => Self::Absent,
        }
    }
}

impl From<FieldType> for Option<Position> {
    fn from(value: FieldType) -> Self {
        match value {
            FieldType::Present(position) => Some(position),
            FieldType::Absent => None,
        }
    }
}
