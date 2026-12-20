//! Resolve file imports against linked packages.
use super::types::{ImportOutcome, Linked, TypeScriptFileNote};
use crate::domain::fact_notes::types::Specifier;
use crate::domain::packages::types::{PackageSet, RepositoryPath};
use ryo_language::author::types::FilePath;
/// Resolve a single module specifier or all imports in a project.
pub(crate) trait LinksServicePort {
    /// Resolves `specifier` written in `path` against `files` and `packages`.
    fn outcome(
        &self,
        files: &[FilePath],
        packages: &PackageSet,
        path: RepositoryPath<'_>,
        specifier: &Specifier,
    ) -> ImportOutcome;
    /// Links all per-file `notes` against `files` and `packages`.
    fn linked(
        &self,
        files: &[FilePath],
        notes: &[TypeScriptFileNote],
        packages: PackageSet,
    ) -> Linked;
}
