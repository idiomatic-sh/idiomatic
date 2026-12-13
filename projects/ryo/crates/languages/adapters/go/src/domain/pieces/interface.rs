//! Contract for the `pieces` domain concept.

use super::types::AstPieces;
use crate::domain::grammar::types::ByteIndex;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;

/// Operations for recording and ordering `go/ast` nodes and `go/token` lexemes.
pub(crate) trait Pieces {
    /// Records a `go/ast` node spanning `from..to`.
    fn node(&self, pieces: &mut AstPieces, kind: Node, from: ByteIndex, to: ByteIndex);
    /// Records a `go/token` lexeme spanning `from..to`.
    fn token(&self, pieces: &mut AstPieces, kind: Token, from: ByteIndex, to: ByteIndex);

    /// Sorts recorded nodes into nesting order.
    fn arrange(&self, pieces: &mut AstPieces);
}
