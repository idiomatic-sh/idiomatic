//! Balanced events delivered under a source borrow.
use super::schema::SyntaxNode;
use crate::{KindBits, TokenDemand};

/// Exclusive end offset in the original input.
type SyntaxEnd = u32;

/// Sink for one balanced preorder traversal. The source outlives all callbacks.
pub trait SyntaxVisitServicePort {
    /// Requested token kinds. Skipping delivery preserves preorder ids and ordinals.
    fn token_demand(&self, kind: KindBits) -> TokenDemand;
    /// Open the next element with its resolved role and operator.
    fn enter(&mut self, node: SyntaxNode);
    /// Close the innermost open element.
    fn leave(&mut self, end: SyntaxEnd);
}
