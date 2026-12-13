//! Contract for the `assignments` domain concept.

use super::types::Operator;
use crate::domain::file_view::types::WalkedTree;
use ryo_language::Position;

/// Operations for reading the operator and left/right sides of Go assignment and range statements.
pub(crate) trait Assignments {
    /// Stream of direct string assignments in this file.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteStatements;
    /// Borrow the worker's kit for the file's assignment statements.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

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
}

/// The statement part of the assignments relation.
pub(crate) trait WriteStatements {
    /// Zip each assignment's targets with its right-hand values, retaining direct strings.
    fn statement_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::AssignsRow>,
    );
}
