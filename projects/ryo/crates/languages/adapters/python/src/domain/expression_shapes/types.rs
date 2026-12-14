//! An occurrence and the expression representing its structural class.

/// Both positions use the file's node identifiers, including embedded segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShapeMember {
    /// Expression occurrence.
    pub(crate) id: ryo_language::Position,
    /// Representative for this expression's shape.
    pub(crate) class: ryo_language::Position,
}

/// An operator or name that contributes to the structural expression key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShapeToken(pub(crate) crate::domain::tokens::types::Token);
