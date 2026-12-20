//! The types of the `field_placing` concept: plain data with no inherent impl.

use crate::domain::fields::types::ChildIndex;

/// Operator token index located within a unary, binary, or assignment child family, or absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OperatorChild {
    /// Child index of the operator token.
    Present(ChildIndex),
    /// The child family does not carry an operator token.
    Absent,
}

impl From<Option<ChildIndex>> for OperatorChild {
    fn from(value: Option<ChildIndex>) -> Self {
        match value {
            Some(index) => Self::Present(index),
            None => Self::Absent,
        }
    }
}

impl From<OperatorChild> for Option<ChildIndex> {
    fn from(value: OperatorChild) -> Self {
        match value {
            OperatorChild::Present(index) => Some(index),
            OperatorChild::Absent => None,
        }
    }
}
