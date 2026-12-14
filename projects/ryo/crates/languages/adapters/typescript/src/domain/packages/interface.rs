//! Contract for repository package assembly, nearest-package ownership, and dependency projections.

use super::types::{
    Containment, Declared, Dependency, Diagnosed, Directory, Fact, ManifestKind, ManifestPath,
    Package, PackageProjection, RepositoryPath,
};
use ryo_language::{FilePackageRow, FilePath, WorkspaceMemberRow};

/// Resolve a path against the declaring package.
pub(crate) trait RelativePathsServicePort {
    /// Resolves `path` relative to `base`, normalizing `.` and `..`.
    fn relative(&self, base: Directory<'_>, path: RepositoryPath<'_>) -> ManifestPath;
}

/// Classify workspace members and expand globs against the linked repository.
pub(crate) trait ManifestPathsServicePort:
    PackageLocationsServicePort + RelativePathsServicePort
{
    /// Whether `path` names a `package.json` or a configuration file.
    fn is_package(&self, path: RepositoryPath<'_>) -> ManifestKind;
}

/// Project rows from a resolved package set only when a reader asks for them.
pub(crate) trait PackageRowsServicePort {
    /// Manifest diagnostics for refused manifests listed in `files`.
    fn diagnoses_in(&self, files: &[FilePath]) -> Vec<Diagnosed>;
    /// Package dependency projection across all repository manifests.
    fn dependencies(&self, files: &[FilePath]) -> PackageProjection<Dependency>;
    /// Workspace member rows across all repository manifests.
    fn members(&self, files: &[FilePath]) -> Vec<WorkspaceMemberRow>;
    /// Nearest-package ownership rows for all files in `files`.
    fn ownership(&self, files: &[FilePath]) -> Vec<FilePackageRow>;
}

/// Reconcile declarations from multiple sources for one manifest.
pub(crate) trait CombineDeclarationsServicePort: Clone + Send + Sync + 'static {
    /// Merges two declarations for the same package manifest.
    fn combined(&self, left: Declared, right: Declared) -> Declared;
}

/// Assemble the package facts of a project.
pub(crate) trait PackagesServicePort: Clone + Send + Sync + 'static {
    /// Recorder shared with the project.
    type Instruments: ryo_language::Instruments;
    /// Assembles per-adapter facts into deduplicated `Package` entries.
    fn assembled(&self, facts: Vec<Fact>) -> Vec<Package>;
}

/// Locate a manifest relative to package directories.
pub(crate) trait PackageLocationsServicePort {
    /// Directory containing `path` (empty at repository root).
    fn directory<'a>(&self, path: RepositoryPath<'a>) -> Directory<'a>;
    /// Whether `path` lies inside `directory`.
    fn within(&self, directory: Directory<'_>, path: RepositoryPath<'_>) -> Containment;
}
