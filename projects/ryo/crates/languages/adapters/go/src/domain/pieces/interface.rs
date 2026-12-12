//! Contract for the `pieces` domain concept.

use super::types::AstPieces;
use crate::domain::grammar::types::{ByteIndex, Concrete, Index};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;

/// Operations for recording and ordering `go/ast` nodes and `go/token` lexemes.
pub(crate) trait Pieces {
    /// Records a `go/ast` node spanning `from..to`.
    fn node(&self, pieces: &mut AstPieces, kind: Node, from: ByteIndex, to: ByteIndex);
    /// Records a `go/ast` node spanning a concrete tree node at `at`.
    fn over(&self, pieces: &mut AstPieces, tree: &Concrete<'_>, kind: Node, at: Index);
    /// Records a `go/token` lexeme spanning `from..to`.
    fn token(&self, pieces: &mut AstPieces, kind: Token, from: ByteIndex, to: ByteIndex);
    /// File-wide ordering, separate from recording each token and node.
    type Arranger<I: ryo_language::Instruments>: ArrangePieces;
    /// Bind a file ordering pass for the linked provider.
    fn arranger<I>(&self, instruments: I) -> Self::Arranger<I>
    where
        I: ryo_language::Instruments;
}

/// Arrange a completed file after discovering all of its nodes.
pub(crate) trait ArrangePieces {
    /// Sorts recorded nodes into nesting order.
    fn arrange(&self, pieces: &mut AstPieces);
}
