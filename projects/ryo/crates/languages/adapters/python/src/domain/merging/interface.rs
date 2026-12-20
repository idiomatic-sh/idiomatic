//! The `merging` concept's interface.

use crate::domain::packages::types::PackageList;

/// The `merging` concept interface.
pub(crate) trait MergingServicePort {
    /// The packages of the manifests: the manifests of one directory are one package, whatever tools wrote them. Its manifest is the first
    /// that names a package, or else the first by path; its name is the first any of them gives; its members, requirements and redirects are
    /// all of theirs, the manifest's own first and then those of the others in the order of their paths, each once. A directory that names
    /// no package and holds no workspace and needs nothing but to build is not a package.
    #[must_use = "returns a value that should be used by the caller"]
    fn merged(&self, found: PackageList) -> PackageList;
}
