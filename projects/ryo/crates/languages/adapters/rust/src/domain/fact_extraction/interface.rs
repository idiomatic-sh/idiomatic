//! Read project notes from a Rust syntax tree.

use crate::domain::fact_notes::types::Note;
use crate::domain::file_view::types::RustTree;

/// Extract module declarations and written paths for the project linker.
pub(crate) trait FactExtractionServicePort {
    /// Read one complete file note.
    fn note_of<'a>(&self, tree: &RustTree<'a>) -> Note<'a>;
}
