//! The `patterns` concept's interface.

use super::types::{PackageMembership, WorkspaceEntry};
use crate::domain::patterns::types::{Directory, Matching, Pattern};

/// The `patterns` concept interface.
pub(crate) trait PatternsServicePort {
    /// Whether the directory `directory` is the one the pattern `pattern` names, both from the same place.
    #[must_use = "returns a value that should be used by the caller"]
    fn matches_directory(&self, pattern: &Pattern, directory: Directory<'_>) -> Matching;

    /// The packages the workspaces hold: those whose directory a pattern of `members` names, less those a pattern of `excludes` names,
    /// patterns taken from the directory of the workspace's manifest.
    #[must_use = "returns a value that should be used by the caller"]
    fn members_of<'a, M>(
        &self,
        packages: impl Iterator<Item = WorkspaceEntry<'a, M>> + Clone,
    ) -> Vec<PackageMembership<M>>
    where
        M: Eq + Clone + 'a;
}
