//! Structured error type returned by strictly iterative flat preorder traversal.

use crate::tree::errors::InvariantError;
use thiserror::Error;

/// Error returned by strictly iterative flat preorder traversal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum FlatWalkError<E> {
    /// The traversed [`crate::tree::types::FlatTree`] violated a structural preorder invariant.
    #[error("flat preorder walk invariant error: {0}")]
    InvalidTree(#[from] InvariantError),
    /// The bound [`super::concepts::visitor::interface::VisitorServicePort`] aborted traversal with its own error.
    #[error("flat preorder visitor error: {0}")]
    Visitor(E),
}
