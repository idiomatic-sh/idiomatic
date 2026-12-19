//! Read Cargo package ownership and workspace membership.
use super::errors::PackagesError;
use super::types::Packages as PackagesData;
use crate::domain::paths::types::{RepoPath, Settlement};
use crate::domain::rust_targets::types::Manifest;
use crate::domain::workspaces::types::Looking;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use std::collections::BTreeSet;

/// Read Cargo packages with the selected project policies.
pub(crate) trait PackagesServicePort {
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
    /// Gather manifest paths for package members, dependencies and target roots.
    fn named_manifests(&self, packages: &PackagesData) -> BTreeSet<RepoPath>;
    /// Select supplied Cargo manifests in the caller's order.
    fn candidates(&self, supplied: &[ManifestFile]) -> Vec<RepoPath>;

    /// Whether discovery can finish without further repository reads.
    fn settled(&self, looking: &Looking) -> Settlement;

    /// What the manifests of the repository declare. `manifests` are the paths of the files named `Cargo.toml`.
    fn read(&self, manifests: &[RepoPath], looking: &mut Looking) -> PackagesData;
}
