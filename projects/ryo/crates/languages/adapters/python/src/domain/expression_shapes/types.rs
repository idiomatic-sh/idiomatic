//! An occurrence and the expression representing its structural class.
use crate::domain::tokens::types::Token;
use ryo_language::ExpressionShapeRow;
use ryo_language::Position;
use std::ops::Deref;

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

/// Outcome of building an `expression_shape` row for one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExpressionShapeRowMatch {
    /// The node is an expression with this shape row.
    Row(ExpressionShapeRow),
    /// The node is not an expression or has no assigned shape class.
    NotExpression,
}

impl From<Option<ExpressionShapeRow>> for ExpressionShapeRowMatch {
    fn from(value: Option<ExpressionShapeRow>) -> Self {
        match value {
            Some(row) => Self::Row(row),
            None => Self::NotExpression,
        }
    }
}

impl From<ExpressionShapeRowMatch> for Option<ExpressionShapeRow> {
    fn from(value: ExpressionShapeRowMatch) -> Self {
        match value {
            ExpressionShapeRowMatch::Row(row) => Some(row),
            ExpressionShapeRowMatch::NotExpression => None,
        }
    }
}

/// Borrowed slice of per-node structural shape classes.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExpressionShapeClasses<'a>(pub &'a [Option<Position>]);

impl Deref for ExpressionShapeClasses<'_> {
    type Target = [Option<Position>];
    fn deref(&self) -> &Self::Target {
        self.0
    }
}

/// Outcome of classifying a token as a structural shape contributor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShapeTokenMatch {
    /// The token contributes to an expression shape key.
    Token(ShapeToken),
    /// The token does not contribute to an expression shape key.
    Ignored,
}

impl From<Option<ShapeToken>> for ShapeTokenMatch {
    fn from(value: Option<ShapeToken>) -> Self {
        match value {
            Some(token) => Self::Token(token),
            None => Self::Ignored,
        }
    }
}

impl From<ShapeTokenMatch> for Option<ShapeToken> {
    fn from(value: ShapeTokenMatch) -> Self {
        match value {
            ShapeTokenMatch::Token(token) => Some(token),
            ShapeTokenMatch::Ignored => None,
        }
    }
}
