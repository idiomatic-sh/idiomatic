//! Contract for the `package_index` domain concept.

use super::types::{Index, IndexedProject, OwningPackage};
use crate::domain::paths::types::RepoPath;
use crate::domain::rust_targets::types::PackageTargetRoots;
use ryo_language::author::types::FilePath;

/// Operations provided by the `package_index` domain concept.
pub(crate) trait PackageIndexServicePort {
    /// The package `file` belongs to: the innermost one whose directory holds it. A target a package declares outside its own
    /// directory brings that target's directory into the package, as deep as it lies; a package's own directory wins a tie.
    fn package_of<'a>(&self, index: &'a Index, file: &RepoPath) -> OwningPackage<'a>;
    /// Exclude output trees before collecting package roots and extents.
    fn build(
        &self,
        files: &[FilePath],
        outputs: &[RepoPath],
        roots: &PackageTargetRoots,
    ) -> IndexedProject;
}
