//! Contract for the `targets` domain concept.

use crate::domain::paths::interface::Paths;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use crate::domain::paths::types::{Asked, Entry, RepoPath};
use crate::domain::rust_targets::types::{Manifest, PackageName, PackageSection, TargetName};

/// Operations provided by the `targets` domain concept.
pub(crate) trait RustTargets {
    /// The discovery bound to the collaborators chosen for this provider.
    type Discovery<P: Paths>: DiscoverTargets;
    /// The batch operation bound to one worker.
    type Batch<I: ryo_language::Instruments, P: Paths>: Batch;

    /// The name a crate's code writes for the package `name`, or for a dependency a manifest binds to `name`: its `-` written `_`, as
    /// Cargo passes it to the compiler.
    fn crate_name(&self, name: &PackageName) -> TargetName;
}

/// Visit target roots across a retained project.
pub(crate) trait Batch {
    /// Repository path semantics.
    type Paths;
    /// Worker instrumentation.
    type Instruments;
    /// Bind the provider's collaborators once for all projects.
    fn new(paths: Self::Paths, instruments: Self::Instruments) -> Self;
    /// Visit each manifest directory and its present target roots, including the caller's extent updates.
    fn visit_roots(
        &self,
        files: &BTreeSet<RepoPath>,
        roots: &BTreeMap<RepoPath, BTreeSet<RepoPath>>,
        emit: impl FnMut(RepoPath, Vec<RepoPath>),
    );
}

/// Discover Cargo package targets using repository path semantics.
pub(crate) trait DiscoverTargets {
    /// Resolves repository-relative files and directories.
    type Paths;
    /// Bind target discovery to the repository's path conventions.
    fn new(paths: Self::Paths) -> Self;
    /// The root file of the library of a package, when it has one: where `[lib]` puts it, or `src/lib.rs` when Cargo finds it there.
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
