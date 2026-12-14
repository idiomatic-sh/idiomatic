//! The `project_namespace` concept's interface.

use super::types::{EntryPresence, EntryShape, ImportedRoot, NamespaceMemberships};
use crate::domain::fact_notes::types::Note;
use ryo_language::{FileId, FilePath};
use std::collections::BTreeSet;

/// The `project_namespace` concept interface.
pub(crate) trait ProjectNamespaceServicePort {
    /// First components of absolute imports, retaining the importing file's identity.
    #[must_use = "returns a value that should be used by the caller"]
    fn imported_roots(&self, notes: &[Option<Note>]) -> Vec<ImportedRoot>;

    /// First components of the absolute imports of the file `number`, from its own note alone.
    #[must_use = "returns a value that should be used by the caller"]
    fn imported_roots_of(&self, number: FileId, note: &Note) -> BTreeSet<ImportedRoot>;

    /// Immediate entries needed to classify only the imported roots demanded by the query, pruning
    /// child probes under any search root whose parent directory is provably `Absent` (REQ-LANGUAGES-8).
    #[must_use = "returns a value that should be used by the caller"]
    fn candidates(
        &self,
        search_roots: Option<&[FilePath]>,
        roots: &[ImportedRoot],
        known_directory: impl Fn(&FilePath) -> Option<EntryPresence>,
    ) -> Vec<FilePath>;

    /// Interpret only the supplied observations. Missing observations remain Unknown, never Absent.
    #[must_use = "returns a value that should be used by the caller"]
    fn memberships(
        &self,
        search_roots: Option<&[FilePath]>,
        roots: &[ImportedRoot],
        incomplete_notes: Vec<FileId>,
        candidate: impl Fn(&FilePath, EntryShape) -> Option<EntryPresence>,
    ) -> NamespaceMemberships;
}
