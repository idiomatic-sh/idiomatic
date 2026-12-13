//! Contract for the `links` domain concept.

use super::types::{GoFileIndex, ImportOutcome, Layout, Owner, PackageImportLink, UnlinkedFile};
use crate::domain::fact_notes::types::{ImportPath, Note};
use crate::domain::modules::types::{Cause, Directory, GoModules, Manifest};
use ryo_language::{ByteSpan, FileId, FilePath};

/// Operations for resolving cross-file Go package import links.
pub(crate) trait Links {
    /// Linked imports available to manifest routes.
    type Model: LinkProjection;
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
    fn linked(&self, files: &[FilePath], notes: &[Option<Note>], modules: GoModules)
    -> Self::Model;
}

/// Relate unresolved imports and their spellings back to the file.
pub(crate) trait LinkProjection {
    /// Returns the byte span of an import link.
    fn link_span(&self, link: &PackageImportLink) -> ByteSpan;
    /// Returns the partial-read cause for an unlinked file.
    fn cause_of(&self, unresolved: &UnlinkedFile) -> Cause;
}
