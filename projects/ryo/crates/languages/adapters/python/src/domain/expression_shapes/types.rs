//! An occurrence and the expression representing its structural class.
use crate::domain::tokens::types::Token;
use ryo_language::Position;

/// Both positions use the file's node identifiers, including embedded segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShapeMember {
    /// Expression occurrence.
    pub(crate) id: Position,
    /// Representative for this expression's shape.
    pub(crate) class: Position,
}

/// An operator or name that contributes to the structural expression key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShapeToken(pub(crate) Token);

/// Operations selected for one worker.
pub(super) struct ExpressionShapesInputs<N> {
    /// Selected nodes.
    pub(super) nodes: N,
}
