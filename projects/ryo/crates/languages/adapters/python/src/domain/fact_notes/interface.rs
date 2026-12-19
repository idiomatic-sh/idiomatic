//! The `fact_notes` concept's interface.

use super::types::Note;
use crate::domain::node::types::SyntaxFile;
use ryo_language::FileColumns;
use ryo_language::author::types::ByteSlice;

/// The `fact_notes` concept interface.
pub(crate) trait FactNotesServicePort: Send + Sync + 'static {
    /// Read the project notes (every static import in source order) from the walked file.
    #[must_use = "project notes carry the file's imports for cross-file resolution"]
    fn noted_walk(
        &self,
        syntax: &SyntaxFile<'_>,
        table: &FileColumns,
        source: ByteSlice<'_>,
    ) -> Note;
}
