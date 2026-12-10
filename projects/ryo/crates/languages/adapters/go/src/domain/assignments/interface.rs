//! Contract for the `assignments` domain concept.

use super::types::Operator;
use crate::domain::file_view::types::WalkedTree;
use ryo_language::Position;

/// Operations for reading the operator and left/right sides of Go assignment and range statements.
pub(crate) trait Assignments {
    /// Returns the assignment operator token and its position, if present.
    fn operator(&self, tree: &WalkedTree<'_>, at: Position) -> Option<Operator>;
    /// Iterates the left-hand target expressions of an assignment or `range` statement.
    fn left<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Iterates the right-hand value expressions of an assignment statement.
    fn right<'a>(
        &self,
        tree: &'a WalkedTree<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
}
