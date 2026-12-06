//! What the git repository adapter is configured with.

use crate::outbound::repository::errors::RepositoryError;
use crate::outbound::repository::types::Worktree;
use asymptote_values::domain::manifest::types::ProductRoot;

/// The git repository adapter's settings: the values and parts its
/// composition chooses.
#[derive(Debug)]
pub(crate) struct RepositoryGitSettings {
    /// The product every question is asked of.
    pub root: ProductRoot,
    /// The hook index Git resolves once for this product during a check.
    pub hook_index: std::sync::OnceLock<Result<std::path::PathBuf, RepositoryError>>,
    /// The repository's working tree, listed once by the edge for every product in it, or why it could not be.
    pub worktree: Result<Worktree, RepositoryError>,
}
