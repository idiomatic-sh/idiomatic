//! Contract for the `links` domain concept.

use super::types::{GoFileIndex, GoFileNote, ImportOutcome, Layout, Linked, Owner};
use crate::domain::fact_notes::types::ImportPath;
use crate::domain::modules::types::{Directory, GoModules, Manifest};
use ryo_language::FileId;
use ryo_language::author::types::FilePath;
/// Operations for resolving cross-file Go package import links.
pub(crate) trait LinksServicePort: Send + Sync {
    /// Converts a `GoFileIndex` to a `FileId`.
    fn file_id(&self, place: GoFileIndex) -> FileId;
    /// Builds the package/module directory layout for a repository.
    fn layout_of<'a>(&self, files: &'a [FilePath], modules: &'a GoModules) -> Layout<'a>;
    /// Finds the nearest owning Go module for `directory`.
    fn owner_of<'a>(&self, layout: &Layout<'a>, directory: Directory<'_>) -> Owner<'a>;
    /// Resolves `path` imported within `module`.
    fn outcome<'a>(
        &self,
        layout: &'a Layout<'_>,
        module: &Manifest,
        path: &ImportPath,
    ) -> ImportOutcome<'a>;
    /// Computes all cross-file source dependencies and unlinked files for the run.
    fn linked(&self, files: &[FilePath], notes: &[GoFileNote], modules: GoModules) -> Linked;
}
