//! Resolve manifest declarations and the local libraries they name.
use super::types::{DeclaredDependency, Dependency, Externs, Shared};
use crate::domain::conditions::types::PlatformCondition;
use crate::domain::paths::types::{Asked, RepoPath};
use crate::domain::rust_targets::types::{Library, Manifest, Platform};
use std::collections::BTreeMap;
/// Resolve paths and aliases with the same project policies.
pub(crate) trait DependenciesServicePort:
    BatchServicePort + ReadDeclarationsServicePort
{
}

/// Index reachable external crates.
pub(crate) trait BatchServicePort {
    /// Group non-self library dependencies by the package and name that import them.
    fn visit_externs(
        &self,
        dependencies: &[Dependency],
        libraries: &BTreeMap<RepoPath, Library>,
    ) -> Externs;
}

/// Read declarations from a Cargo manifest.
pub(crate) trait ReadDeclarationsServicePort {
    /// The dependencies of the manifest in `directory`, each with the manifest of its package when it names a directory of the repository.
    fn declared_of(
        &self,
        directory: &RepoPath,
        manifest: &Manifest,
        shared: Shared<'_>,
        platforms: &mut Asked<Platform, PlatformCondition>,
    ) -> Vec<DeclaredDependency>;
}
