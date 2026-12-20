//! Contract for repository package assembly, nearest-package ownership, and dependency projections.
use super::types::{
    AssembledPackages, Containment, Declared, Directory, ManifestKind, ManifestPath, PackageFacts,
    RepositoryPath,
};
use ryo_language::Instruments as InstrumentsPort;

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

/// Reconcile declarations from multiple sources for one manifest.
pub(crate) trait CombineDeclarationsServicePort: Clone + Send + Sync + 'static {
    /// Merges two declarations for the same package manifest.
    fn combined(&self, left: Declared, right: Declared) -> Declared;
}

/// Assemble the package facts of a project.
pub(crate) trait PackagesServicePort:
    ManifestPathsServicePort + Clone + Send + Sync + 'static
{
    /// Recorder shared with the project.
    type Instruments: InstrumentsPort;
    /// Policy selected to reconcile facts from multiple readers.
    type Declarations: CombineDeclarationsServicePort;
    /// Assembles per-adapter facts into deduplicated `Package` entries.
    fn assembled(&self, facts: PackageFacts) -> AssembledPackages;
}

/// Locate a manifest relative to package directories.
pub(crate) trait PackageLocationsServicePort {
    /// Directory containing `path` (empty at repository root).
    fn directory<'a>(&self, path: RepositoryPath<'a>) -> Directory<'a>;
    /// Whether `path` lies inside `directory`.
    fn within(&self, directory: Directory<'_>, path: RepositoryPath<'_>) -> Containment;
}
