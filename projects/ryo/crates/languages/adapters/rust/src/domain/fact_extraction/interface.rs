//! Read project notes from a Rust syntax tree.

use crate::domain::fact_notes::types::Note;
use ryo_language::author::concepts::element_reads::types::Tree;

/// Extract module declarations and written paths for the project linker.
pub(crate) trait FactExtractionServicePort {
    /// Read one complete file note.
    fn note_of<'a>(&self, tree: &Tree<'a>) -> Note<'a>;
}
