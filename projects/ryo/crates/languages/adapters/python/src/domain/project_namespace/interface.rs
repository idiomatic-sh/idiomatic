//! The `project_namespace` concept's interface.

use super::types::{EntryPresence, EntryShape, ImportedRoot, NamespaceMemberships};
use crate::domain::fact_notes::types::Note;
use ryo_language::FileId;
use ryo_language::author::types::FilePath;
use std::collections::BTreeSet;

/// The `project_namespace` concept interface.
pub(crate) trait ProjectNamespaceServicePort {
    /// First components of absolute imports, retaining the importing file's identity.
    #[must_use = "returns a value that should be used by the caller"]
    fn imported_roots(&self, notes: &[Option<Note>]) -> Vec<ImportedRoot>;

    /// First components of the absolute imports of the file `number`, from its own note alone.
    #[must_use = "returns a value that should be used by the caller"]
    fn imported_roots_of(&self, number: FileId, note: &Note) -> BTreeSet<ImportedRoot>;

    /// Bind the project lookup for this observation batch.
    type Session<'a, F>: NamespaceQueriesServicePort
    where
        Self: 'a,
        F: Fn(&FilePath, EntryShape) -> Option<EntryPresence>;

    /// Borrow this worker before binding the observation source of one request.
    fn session<'a, F>(&'a self) -> impl FnOnce(F) -> Self::Session<'a, F>
    where
        F: Fn(&FilePath, EntryShape) -> Option<EntryPresence>;
}

/// Namespace operations with a bound observation source.
pub(crate) trait NamespaceQueriesServicePort {
    /// Immediate entries needed to classify only the imported roots demanded by the query, pruning
    /// child probes under any search root whose parent directory is provably `Absent` (REQ-LANGUAGES-8).
    #[must_use = "returns a value that should be used by the caller"]
    fn candidates(
        &self,
        search_roots: Option<&[FilePath]>,
        roots: &[ImportedRoot],
    ) -> Vec<FilePath>;

    /// Interpret only the supplied observations. Missing observations remain Unknown, never Absent.
    #[must_use = "returns a value that should be used by the caller"]
    fn memberships(
        &self,
        search_roots: Option<&[FilePath]>,
        roots: &[ImportedRoot],
        incomplete_notes: Vec<FileId>,
    ) -> NamespaceMemberships;
}
