//! Structured error type returned by strictly iterative flat preorder traversal.

use crate::tree::errors::TreeInvariantError;
use core::fmt::{Display, Formatter, Result as FmtResult};

/// Error returned by [`super::types::FlatPreorderWalk::run`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatWalkError<E> {
    /// The traversed [`crate::tree::types::FlatTree`] violated a structural preorder invariant.
    InvalidTree(TreeInvariantError),
    /// The bound [`super::interface::FlatVisitorServicePort`] aborted traversal with its own error.
    Visitor(E),
}

impl<E> From<TreeInvariantError> for FlatWalkError<E> {
    #[inline]
    fn from(error: TreeInvariantError) -> Self {
        Self::InvalidTree(error)
    }
}

impl<E> Display for FlatWalkError<E>
where
    E: Display,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::InvalidTree(error) => write!(f, "flat preorder walk invariant error: {error}"),
            Self::Visitor(error) => write!(f, "flat preorder visitor error: {error}"),
        }
    }
}
