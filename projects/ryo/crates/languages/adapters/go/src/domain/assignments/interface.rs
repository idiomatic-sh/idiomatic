//! Contract for the `assignments` domain concept.

use super::types::Operator;
use crate::domain::file_view::types::WalkedTree;
use ryo_language::Position;

/// Operations for reading the operator and left/right sides of Go assignment and range statements.
pub(crate) trait AssignmentsServicePort {
    /// Returns the assignment operator token and its position, if present.
    fn operator(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Operator>;
    /// Iterates the left-hand target expressions of an assignment or `range` statement.
    fn left<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Iterates the right-hand value expressions of an assignment statement.
    fn right<'a>(
        &self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Zip each assignment's targets with its right-hand values, retaining direct strings.
    /// The iterator holds the measurement span until the caller drops it.
    fn statement_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::AssignsRow> + 'a;
}
