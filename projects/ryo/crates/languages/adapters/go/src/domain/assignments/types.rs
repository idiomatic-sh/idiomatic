//! The types of the `assignments` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use crate::domain::tokens::types::Token;
use ryo_language::Position;
/// The operator of an assignment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Operator {
    /// Its token, among the tokens of the element.
    pub at: Position,
    /// Which operator it is.
    pub token: Token,
}

/// Result of locating the assignment operator token of a statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AssignmentOperator {
    /// The statement carries this assignment operator token.
    Present(Operator),
    /// The statement carries no assignment operator token.
    Absent,
}

impl From<Option<Operator>> for AssignmentOperator {
    fn from(value: Option<Operator>) -> Self {
        match value {
            Some(operator) => Self::Present(operator),
            None => Self::Absent,
        }
    }
}

impl From<AssignmentOperator> for Option<Operator> {
    fn from(value: AssignmentOperator) -> Self {
        match value {
            AssignmentOperator::Present(operator) => Some(operator),
            AssignmentOperator::Absent => None,
        }
    }
}
