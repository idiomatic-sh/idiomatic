//! Contract for the `targets` domain concept.
use crate::domain::paths::types::{Asked, Entry, RepoPath};
use crate::domain::rust_targets::types::Package;
use crate::domain::rust_targets::types::{Manifest, PackageName, PackageSection, TargetName};
use std::collections::{BTreeMap, BTreeSet};

/// Operations provided by the `targets` domain concept.
pub(crate) trait RustTargetsServicePort:
    BatchServicePort + DiscoverTargetsServicePort + CrateNamesServicePort
{
}

/// Naming policy used when a dependency is imported under an alias.
pub(crate) trait CrateNamesServicePort {
    /// The name a crate's code writes for the package `name`, or for a dependency a manifest binds to `name`: its `-` written `_`, as
    /// Cargo passes it to the compiler.
    fn crate_name(&self, name: &PackageName) -> TargetName;
}

/// Visit target roots across a retained project.
pub(crate) trait BatchServicePort {
    /// Return retained packages with their declared target roots in manifest order.
    fn visit_roots(
        &self,
        files: &BTreeSet<RepoPath>,
        roots: &BTreeMap<RepoPath, BTreeSet<RepoPath>>,
    ) -> Vec<Package>;
}

/// Discover Cargo package targets using repository path semantics.
pub(crate) trait DiscoverTargetsServicePort {
    /// Select the package's explicit or implicit library root.
    fn library_of(
        &self,
        directory: &RepoPath,
        manifest: &Manifest,
        package: &PackageSection,
        entries: &mut Asked<RepoPath, Vec<Entry>>,
    ) -> Option<RepoPath>;

    /// The name the code of a dependent writes for the library of a package it does not rename: `[lib] name`, or else the package's
    /// name with each `-` as `_`.
    fn library_name(&self, manifest: &Manifest, package: &PackageSection) -> TargetName;

    /// The source file of every target of the package in `directory`.
    fn targets_of(
        &self,
        directory: &RepoPath,
        manifest: &Manifest,
        package: &PackageSection,
        entries: &mut Asked<RepoPath, Vec<Entry>>,
    ) -> BTreeSet<RepoPath>;
}
