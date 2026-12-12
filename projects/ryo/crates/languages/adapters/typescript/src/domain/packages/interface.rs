//! Contract for repository package assembly, nearest-package ownership, and dependency projections.

use super::types::{
    Containment, Declared, Dependency, Diagnosed, Directory, Fact, ManifestKind, ManifestPath,
    Package, PackageName, PackageProjection, PackageSet, RepositoryPath,
};
use ryo_language::{FileId, FilePackageRow, FilePath, Symbol, Symbols, WorkspaceMemberRow};

/// Pure operations over TypeScript package manifests and repository files.
pub(crate) trait Packages {
    /// Project operation bound to the provider's measuring kit.
    type PackageAssembler<I: ryo_language::Instruments>: AssemblePackages;

    /// Bind the project operation once when linking the provider.
    fn assembler<I>(&self, instruments: I) -> Self::PackageAssembler<I>
    where
        I: ryo_language::Instruments;

    /// Directory containing `path` (empty at repository root).
    fn directory<'a>(&self, path: RepositoryPath<'a>) -> Directory<'a>;
    /// Resolves `path` relative to `base`, normalizing `.` and `..`.
    fn relative(&self, base: Directory<'_>, path: RepositoryPath<'_>) -> ManifestPath;
    /// Whether `path` names a `package.json` or a configuration file.
    fn is_package(&self, path: RepositoryPath<'_>) -> ManifestKind;
    /// Whether `path` lies inside `directory`.
    fn within(&self, directory: Directory<'_>, path: RepositoryPath<'_>) -> Containment;
    /// Nearest enclosing package manifest for `path`.
    fn owner<'a>(&self, packages: &'a PackageSet, path: RepositoryPath<'_>) -> Option<&'a Package>;
    /// File id of `path` in `files`, if present.
    fn file(&self, files: &[FilePath], path: &ManifestPath) -> Option<FileId>;
    /// Manifest diagnostics for refused manifests listed in `files`.
    fn diagnoses_in(&self, files: &[FilePath], packages: &PackageSet) -> Vec<Diagnosed>;
    /// Package dependency projection across all repository manifests.
    fn dependencies(
        &self,
        files: &[FilePath],
        packages: &PackageSet,
    ) -> PackageProjection<Dependency>;
    /// Workspace member rows across all repository manifests.
    fn members(&self, files: &[FilePath], packages: &PackageSet) -> Vec<WorkspaceMemberRow>;
    /// Merges two declarations for the same package manifest.
    fn combined(&self, left: Declared, right: Declared) -> Declared;
    /// Nearest-package ownership rows for all files in `files`.
    fn ownership(&self, files: &[FilePath], packages: &PackageSet) -> Vec<FilePackageRow>;
    /// Interns `name` as a derived symbol in `symbols`.
    fn named(&self, symbols: &mut Symbols, name: &PackageName) -> Symbol;
    /// Wraps `rows` with the refused manifests of `packages`.
    fn projected<Row>(&self, packages: &PackageSet, rows: Vec<Row>) -> PackageProjection<Row>;
}

/// Assemble the package facts of a project.
pub(crate) trait AssemblePackages {
    /// Assembles per-adapter facts into deduplicated `Package` entries.
    fn assembled(&self, facts: Vec<Fact>) -> Vec<Package>;
}
