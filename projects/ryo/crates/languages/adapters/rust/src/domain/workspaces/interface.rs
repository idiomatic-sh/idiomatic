//! Contract for the `workspaces` domain concept.
use super::errors::WorkspacesError;
use super::types::{
    Exclusion, Looking, Reason, WorkspaceConfiguration, WorkspaceMembers, WorkspaceRoot,
};
use crate::domain::paths::types::{RepoPath, RepoPathList, Settlement};
use crate::domain::rust_targets::types::{Manifest, WorkspaceSection};
use ryo_language::connection::concepts::manifest::types::ManifestFile;

/// Operations provided by the `workspaces` domain concept.
pub(crate) trait WorkspacesServicePort {
    /// The manifest at `path`, as it was told; why it cannot be read when it could not be, and a stand-in while it is wanted.
    fn load(&self, looking: &mut Looking, path: &RepoPath) -> Result<Manifest, Reason>;

    /// The configurations above `directory`, nearest first, as they were told.
    fn configurations_above(
        &self,
        looking: &mut Looking,
        directory: &RepoPath,
    ) -> impl Iterator<Item = WorkspaceConfiguration> + use<Self>;

    /// The manifest of the workspace the package at `path` is in, when there is one.
    fn root_of(&self, looking: &mut Looking, path: &RepoPath) -> WorkspaceRoot;

    /// Whether the workspace in `root` leaves the directory `path` out.
    fn excluded(&self, workspace: &WorkspaceSection, root: &RepoPath, path: &RepoPath)
    -> Exclusion;

    /// The manifests of the members of the workspace whose manifest is `root`.
    ///
    /// # Errors
    ///
    /// `Unreadable` when the root cannot be read, `Member` when a member cannot.
    fn members_of(
        &self,
        looking: &mut Looking,
        root: &RepoPath,
    ) -> Result<WorkspaceMembers, WorkspacesError>;

    /// Whether a pass met anything it was not told: any of the things it asks about.
    fn settled(&self, looking: &Looking) -> Settlement;
    /// Keep supplied Cargo manifest paths in input order for the workspace pass.
    fn candidates(&self, supplied: &[ManifestFile]) -> RepoPathList;
}
