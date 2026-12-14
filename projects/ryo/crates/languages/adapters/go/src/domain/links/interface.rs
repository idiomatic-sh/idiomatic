//! Contract for the `links` domain concept.

use super::types::{
    GoFileIndex, ImportOutcome, Layout, Linked, Owner, PackageImportLink, UnlinkedFile,
};
use crate::domain::fact_notes::types::{ImportPath, Note};
use crate::domain::modules::types::{Cause, Directory, GoModules, Manifest};
use ryo_language::{ByteSpan, FileId, FilePath, ManifestInput};

/// Operations for resolving cross-file Go package import links.
pub(crate) trait Links {
    /// Intern a spelling in the linked project's symbol table.
    fn named_symbol(
        &self,
        symbols: &mut ryo_language::Symbols,
        text: ryo_language::NameText<'_>,
    ) -> ryo_language::Symbol;

    /// Resolver constructed at provider link time.
    type Resolver<I: ryo_language::Instruments>: ResolveLinks;

    /// Bind the kit once for all project requests.
    fn resolver<I>(&self, instruments: I) -> Self::Resolver<I>
    where
        I: ryo_language::Instruments;

    /// Converts a `GoFileIndex` to a `FileId`.
    fn file_id(&self, place: GoFileIndex) -> FileId;
    /// Returns the byte span of an import link.
    fn link_span(&self, link: &PackageImportLink) -> ByteSpan;
    /// Returns the partial-read cause for an unlinked file.
    fn cause_of(&self, unresolved: &UnlinkedFile) -> Cause;
    /// Borrows the resolved modules from a `ManifestInput<Linked>`.
    fn modules_in<'a>(&self, input: &ManifestInput<'a, Linked>) -> &'a GoModules;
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
}

/// One whole-project operation over notes and manifest data.
pub(crate) trait ResolveLinks {
    /// Computes all cross-file source dependencies and unlinked files for the run.
    fn linked(&self, files: &[FilePath], notes: &[Option<Note>], modules: GoModules) -> Linked;
}
