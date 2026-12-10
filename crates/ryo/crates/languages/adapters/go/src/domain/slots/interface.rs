//! Contract for the `slots` domain concept.

use super::types::{FieldSlot, Referencing};
use crate::domain::file_view::types::WalkedTree;
use ryo_language::Position;

/// Operations for classifying Go identifier slots and references.
pub(crate) trait Slots {
    /// Classifies the syntactic slot of an identifier node.
    fn slot_of(&self, tree: &WalkedTree<'_>, ident: Position) -> FieldSlot;
    /// Classifies whether an identifier or selector expression is a reference.
    fn referencing(&self, tree: &WalkedTree<'_>, at: Position) -> Referencing;
}
