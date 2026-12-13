//! Contract for the `packages` domain concept.

use crate::domain::dependencies::types::Dependency;
use std::collections::BTreeMap;

#[cfg(test)]
use super::errors::PackagesError;
use super::types::{Analysis, Cause, Diagnosed, PackageRefusal};
use crate::domain::paths::types::RepoPath;
#[cfg(test)]
use crate::domain::rust_targets::types::Manifest;
use crate::domain::workspaces::types::Looking;

/// Operations provided by the `packages` domain concept.
pub(crate) trait Packages {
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
