//! Contract for repository package assembly, nearest-package ownership, and dependency projections.

use super::types::{
    Containment, Declared, Dependency, Diagnosed, Directory, Fact, ManifestKind, ManifestPath,
    Package, PackageName, PackageProjection, PackageSet, RepositoryPath,
};
use ryo_language::{FileId, FilePackageRow, FilePath, Symbol, Symbols, WorkspaceMemberRow};

/// Intern only derived manifest spellings, independent of any source file.
pub(crate) trait ManifestSymbols {
    /// Store one spelling in the project dictionary.
    fn intern(&self, symbols: &mut Symbols, text: ryo_language::NameText<'_>) -> Symbol;
}

/// Pure operations over TypeScript package manifests and repository files.
pub(crate) trait Packages: PackageLocations {
    /// Use the same project dictionary for package names and other manifest spellings.
    fn symbols(&self) -> &impl ManifestSymbols;

    /// The project operation bound to its root-selected collaborators.
    type Assembler: AssemblePackages;
    /// Bind the declarations and the kit for package assembly.
    fn assembler(&self) -> Self::Assembler;

    /// Resolves `path` relative to `base`, normalizing `.` and `..`.
    fn relative(&self, base: Directory<'_>, path: RepositoryPath<'_>) -> ManifestPath;
    /// Whether `path` names a `package.json` or a configuration file.
    fn is_package(&self, path: RepositoryPath<'_>) -> ManifestKind;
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
    /// Nearest-package ownership rows for all files in `files`.
    fn ownership(&self, files: &[FilePath], packages: &PackageSet) -> Vec<FilePackageRow>;
    /// Interns `name` as a derived symbol in `symbols`.
    fn named(&self, symbols: &mut Symbols, name: &PackageName) -> Symbol;
    /// Wraps `rows` with the refused manifests of `packages`.
    fn projected<Row>(&self, packages: &PackageSet, rows: Vec<Row>) -> PackageProjection<Row>;
}

/// Reconcile declarations from multiple sources for one manifest.
pub(crate) trait CombineDeclarations {
    /// Merges two declarations for the same package manifest.
    fn combined(&self, left: Declared, right: Declared) -> Declared;
}

/// Assemble the package facts of a project.
pub(crate) trait AssemblePackages {
    /// Merge rule bound to the assembler.
    type Declarations: CombineDeclarations;
    /// Borrow the provider's rule for merging facts about the same package.
    fn declarations(&self) -> &Self::Declarations;
    /// Assembles per-adapter facts into deduplicated `Package` entries.
    fn assembled(&self, facts: Vec<Fact>) -> Vec<Package>;
}

/// Locate a manifest relative to package directories.
pub(crate) trait PackageLocations {
    /// Directory containing `path` (empty at repository root).
    fn directory<'a>(&self, path: RepositoryPath<'a>) -> Directory<'a>;
    /// Whether `path` lies inside `directory`.
    fn within(&self, directory: Directory<'_>, path: RepositoryPath<'_>) -> Containment;
}
