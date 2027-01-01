//! Measured preorder traversal contract for flat preorder trees.

use super::errors::FlatWalkError;
use crate::tree::types::{FlatTree, ValidatedFlatTree};

/// Measured strictly iterative O(1)-call-stack preorder traversal service bound to one visitor.
pub trait WalkServicePort<K, F> {
    /// Error type propagated by the bound visitor.
    type Error;

    /// Execute a strictly iterative preorder walk over `tree` driving the bound visitor.
    ///
    /// # Errors
    /// Returns [`FlatWalkError::InvalidTree`] on structural violations or
    /// [`FlatWalkError::Visitor`] on visitor abort.
    fn walk(&mut self, tree: FlatTree<'_, K, F>) -> Result<(), FlatWalkError<Self::Error>>;

    /// Execute a strictly iterative preorder walk over a validated `tree` driving the bound visitor.
    ///
    /// # Errors
    /// Returns [`FlatWalkError::InvalidTree`] on structural violations or
    /// [`FlatWalkError::Visitor`] on visitor abort.
    fn walk_validated(
        &mut self,
        tree: ValidatedFlatTree<'_, K, F>,
    ) -> Result<(), FlatWalkError<Self::Error>>;
}
