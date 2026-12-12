//! The `patterns` concept's interface.

use crate::domain::patterns::types::{Directory, Matching, Pattern};

/// The `patterns` concept interface.
pub(crate) trait Patterns {
    /// Workspace matcher for one repository.
    type Matcher<'i, I: ryo_language::Instruments + 'i>: MatchWorkspaces;

    /// Bind the matching pass to the requesting project worker.
    fn matcher<'i, I>(&self, instruments: &'i I) -> Self::Matcher<'i, I>
    where
        I: ryo_language::Instruments;

    /// Whether the directory `directory` is the one the pattern `pattern` names, both from the same place.
    #[must_use = "returns a value that should be used by the caller"]
    fn matches_directory(&self, pattern: &Pattern, directory: Directory<'_>) -> Matching;
}

/// Resolve complete workspace membership in declaration order.
pub(crate) trait MatchWorkspaces {
    /// The packages the workspaces hold: those whose directory a pattern of `members` names, less those a pattern of `excludes` names,
    /// patterns taken from the directory of the workspace's manifest.
    #[must_use = "returns a value that should be used by the caller"]
    fn members_of<P>(&self, packages: &[P]) -> Vec<P::Membership>
    where
        P: WorkspaceEntry;
}

/// The manifest information used when matching workspace globs.
pub(crate) trait WorkspaceEntry {
    /// Identity used to exclude the workspace itself.
    type Manifest: Eq;
    /// A selected workspace and its member.
    type Membership;
    /// Manifest identity in the repository.
    fn manifest(&self) -> &Self::Manifest;
    /// Base directory for relative patterns.
    fn directory(&self) -> Directory<'_>;
    /// Include patterns declared by this workspace.
    fn members(&self) -> &[Pattern];
    /// Exclusions take precedence over includes.
    fn excludes(&self) -> &[Pattern];
    /// Materialize only the selected memberships.
    fn membership(&self, member: &Self) -> Self::Membership;
}
