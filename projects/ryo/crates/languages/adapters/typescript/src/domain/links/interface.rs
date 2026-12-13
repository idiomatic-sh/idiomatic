//! Contract for TypeScript cross-file module link resolution.

use super::types::{
    Candidate, Cause, FilePlace, ImportOutcome, Linked, TypeScriptImportLink, Unresolved,
};
use crate::domain::fact_notes::types::{Note, Specifier};
use crate::domain::packages::interface::Packages;
use crate::domain::packages::types::{Directory, PackageSet, RepositoryPath};
use ryo_language::{ByteSpan, FileId, FilePath, ManifestInput};

/// Operations resolving module specifiers to repository files and building `Linked` models.
pub(crate) trait Links {
    /// Resolver constructed at provider link time.
    type Resolver<I: ryo_language::Instruments, P: Packages>: ResolveLinks;

    /// Bind the kit once for all project requests.
    fn resolver<I, P>(&self, instruments: I, packages: P) -> Self::Resolver<I, P>
    where
        I: ryo_language::Instruments,
        P: Packages;

    /// Converts `place` to its `FileId`.
    fn file_id(&self, place: FilePlace) -> FileId;
    /// Byte span of `link`.
    fn link_span(&self, link: &TypeScriptImportLink) -> ByteSpan;
    /// Partial-read cause text for `unresolved`.
    fn cause_of(&self, unresolved: &Unresolved) -> Cause;
    /// Clones the derived `Linked` model from `input`.
    fn linked_in(&self, input: &ManifestInput<'_, Linked>) -> Linked;
    /// Borrows the resolved `PackageSet` from `input`.
    fn packages_in<'a>(&self, input: &ManifestInput<'a, Linked>) -> &'a PackageSet;
    /// Resolves `path` from `base` without leaving the repository root.
    fn normalized(&self, base: Directory<'_>, path: RepositoryPath<'_>) -> Option<Candidate>;
    /// Probes TypeScript/JavaScript extensions and `index.*` for `path` in `files`.
    fn probed(&self, files: &[FilePath], path: RepositoryPath<'_>) -> Option<FileId>;
    /// Resolves a bare specifier using paths and baseUrl.
    fn bare(
        &self,
        files: &[FilePath],
        packages: &PackageSet,
        path: RepositoryPath<'_>,
        specifier: &Specifier,
    ) -> ImportOutcome;
}

/// One whole-project operation over notes and manifest data.
pub(crate) trait ResolveLinks {
    /// Resolves `specifier` written in `path` against `files` and `packages`.
    fn outcome(
        &self,
        files: &[FilePath],
        packages: &PackageSet,
        path: RepositoryPath<'_>,
        specifier: &Specifier,
    ) -> ImportOutcome;
    /// Links all per-file `notes` against `files` and `packages`.
    fn linked(&self, files: &[FilePath], notes: &[Option<Note>], packages: PackageSet) -> Linked;
}
