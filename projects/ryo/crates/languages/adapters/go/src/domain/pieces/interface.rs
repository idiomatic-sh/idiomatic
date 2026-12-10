//! Contract for the `pieces` domain concept.

use super::types::{AstPieces, Lexeme};
use crate::domain::grammar::types::{ByteIndex, Concrete, Index};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;

/// Operations for recording and ordering `go/ast` nodes and `go/token` lexemes.
pub(crate) trait Pieces {
    /// Records a `go/ast` node spanning `from..to`.
    fn node(&self, pieces: &mut AstPieces, kind: Node, from: ByteIndex, to: ByteIndex);
    /// Records a `go/ast` node spanning a concrete tree node at `at`.
    fn over(&self, pieces: &mut AstPieces, tree: &Concrete<'_>, kind: Node, at: Index);
    /// Records a `go/token` lexeme spanning `from..to`.
    fn token(&self, pieces: &mut AstPieces, kind: Token, from: ByteIndex, to: ByteIndex);
    /// Records a decoded string literal token spanning `from..to`.
    fn string(&self, pieces: &mut AstPieces, from: ByteIndex, to: ByteIndex, value: NameText<'_>);
    /// Returns the decoded text stored for `lexeme`, if any.
    fn value_of<'a>(&self, pieces: &'a AstPieces, lexeme: &Lexeme) -> Option<NameText<'a>>;
    /// Sorts recorded nodes into nesting order.
    fn arrange(&self, pieces: &mut AstPieces);
}
