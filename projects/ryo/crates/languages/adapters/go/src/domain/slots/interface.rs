//! Contract for the `slots` domain concept.

use super::types::{FieldSlot, Referencing};
use crate::domain::file_view::types::{WalkWords, WalkedTree};
use ryo_language::Position;

/// Operations for classifying Go identifier slots and references.
pub(crate) trait SlotsServicePort {
    /// Classifies the syntactic slot of an identifier node.
    fn slot_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        ident: Position,
    ) -> FieldSlot;
    /// Classifies whether an identifier or selector expression is a reference.
    fn referencing(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Referencing;
    /// Stream reference rows from one Go file.
    /// The iterator holds the measurement span until the caller drops it.
    fn reference_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::ReferenceRow> + 'a;
}
