//! Contract for the `packages` domain concept.

use crate::domain::dependencies::types::DeclaredDependency;
use crate::domain::dependencies::types::Dependency;
use std::collections::BTreeMap;

use super::errors::PackagesError;
use super::types::{Analysis, Cause, Diagnosed, PackageRefusal};
use crate::domain::paths::types::RepoPath;
use crate::domain::rust_targets::types::Manifest;
use crate::domain::workspaces::types::Looking;

/// Operations provided by the `packages` domain concept.
pub(crate) trait Packages {
    /// The reader bound to the collaborators chosen for this provider.
    type Reader<I: ryo_language::Instruments,
    P: crate::domain::paths::interface::Paths,
    W: crate::domain::workspaces::interface::Workspaces,
    T: crate::domain::rust_targets::interface::DiscoverTargets,
    D: crate::domain::dependencies::interface::ReadDeclarations>: ReadPackages;
    /// The name `text` as a name made after the files were read: the manifests' texts are in no file's bytes.
    fn named(
        &self,
        symbols: &mut ryo_language::Symbols,
        text: ryo_language::NameText<'_>,
    ) -> ryo_language::Symbol;

    /// Why a manifest Cargo refused leaves the rows of a relation partly read.
    fn refusal_cause(&self, refusal: &PackageRefusal) -> Cause;

    /// Whether a refused manifest leaves which workspace holds it unread.
    fn refused_membership(&self, refusal: &PackageRefusal) -> Analysis;

    /// The manifests refused that are among the `files` the run lists.
    fn diagnoses_in(
        &self,
        files: &[ryo_language::FilePath],
        packages: &super::types::Packages,
    ) -> Vec<Diagnosed>;

    /// Whether the package a dependency is on is held by no workspace that was read.
    fn is_unanalyzed(&self, packages: &super::types::Packages, dependency: &Dependency)
    -> Analysis;

    /// The manifests the packages name that are not among the `files` the run lists.
    fn unlisted_among(
        &self,
        files: &[ryo_language::FilePath],
        packages: &super::types::Packages,
    ) -> Vec<RepoPath>;

    /// The number of each manifest the packages name.
    fn numbered(
        &self,
        files: &[ryo_language::FilePath],
        packages: &super::types::Packages,
    ) -> BTreeMap<RepoPath, ryo_language::FileId>;

    /// Why a dependency on a package that no workspace holds leaves the rows partly read.
    fn unanalyzed_cause(&self, depender: &RepoPath, target: &RepoPath) -> Cause;
}

/// Perform one pass over the supplied paths and the repository answers available so far.
pub(crate) trait ReadPackages {
    /// Provider selection for instruments.
    type Instruments;
    /// Provider selection for paths.
    type Paths;
    /// Provider selection for workspaces.
    type Workspaces;
    /// Provider selection for targets.
    type Targets;
    /// Provider selection for dependencies.
    type Dependencies;
    /// Bind a complete Cargo discovery pass at the provider root.
    fn new(
        instruments: Self::Instruments,
        paths: Self::Paths,
        workspaces: Self::Workspaces,
        targets: Self::Targets,
        dependencies: Self::Dependencies,
    ) -> Self;
    /// Where the outputs of the workspace in `directory` go, relative to the root when they go inside it: where the nearest configuration
    /// that names a directory for them says, else `target` in the workspace's directory.
    fn output_of(&self, looking: &mut Looking, directory: &RepoPath) -> Option<RepoPath>;
    /// The manifest of the workspace the package at `candidate` is in: its own when it is in none or is left out of the one above it.
    ///
    /// # Errors
    ///
    /// `NotAMember` when a workspace above it neither holds it nor leaves it out, `NoWorkspaceToInheritFrom` when it takes a value from a
    /// workspace it is not in, `Workspaces` when the workspace cannot be read.
    fn workspace_root(
        &self,
        looking: &mut Looking,
        candidate: &RepoPath,
        manifest: &Manifest,
    ) -> Result<RepoPath, PackagesError>;
    /// The dependency a member's manifest declares, as the packages hold it: from the member's manifest.
    fn dependency_of(member: &RepoPath, dependency: DeclaredDependency) -> Dependency;
    /// Perform the discover step.
    #[must_use = "discarding the returned value drops computed data"]
    fn discover(&self, manifests: &[RepoPath], looking: &mut Looking) -> super::types::Packages;
    /// Records targets, library, membership, and dependencies for one workspace `member`.
    fn record_member(
        &self,
        looking: &mut Looking,
        root: &RepoPath,
        root_directory: &RepoPath,
        root_manifest: &Manifest,
        member: &RepoPath,
        packages: &mut super::types::Packages,
    );
    /// The manifest of the workspace the package at `candidate` is in.
    #[cfg(test)]
    fn root_for(
        &self,
        looking: &mut Looking,
        candidate: &RepoPath,
        manifest: &Manifest,
    ) -> Result<RepoPath, PackagesError>;

    /// Select supplied Cargo manifests in the caller's order.
    fn candidates(&self, supplied: &[ryo_language::ManifestFile]) -> Vec<RepoPath>;

    /// Whether discovery can finish without further repository reads.
    fn settled(&self, looking: &Looking) -> crate::domain::paths::types::Settlement;

    /// What the manifests of the repository declare. `manifests` are the paths of the files named `Cargo.toml`.
    fn read(&self, manifests: &[RepoPath], looking: &mut Looking) -> super::types::Packages;
}
