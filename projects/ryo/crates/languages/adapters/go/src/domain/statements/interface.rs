//! Contract for the `statements` domain concept.

use crate::domain::grammar::types::{Concrete, Index};
use crate::domain::nodes::types::Node;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tokens::types::Token;

/// Operations for extracting `go/ast` statement shapes from a concrete Go tree.
pub(crate) trait StatementsServicePort {
    /// Records a statement that holds clauses (`kind`) and its enclosing `BlockStmt`.
    fn clauses(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, kind: Node, at: Index);
    /// Records a `TypeSwitchStmt`, its header statement, and its `TypeAssertExpr`.
    fn type_switch(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records a `RangeStmt` or `ForStmt`.
    fn repetition(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records a receive statement in a `select` (`AssignStmt` or `ExprStmt`).
    fn receive(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records a `LabeledStmt` (and trailing `EmptyStmt` when the label has no statement).
    fn labeled(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index);
    /// Records a `BranchStmt` (and its bare keyword token when childless).
    fn branch(&self, tree: &Concrete<'_>, pieces: &mut AstPieces, at: Index, jump: Token);
}
