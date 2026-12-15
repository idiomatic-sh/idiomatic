//! Contract for the `link_state` domain concept.
use crate::domain::packages::types::{Located, Packages};
use crate::domain::paths::types::RepoPath;
use ryo_language::FilePath;
use std::collections::BTreeSet;

/// Operations provided by the `link_state` domain concept.
pub(crate) trait LinkState: Send + Sync {
    /// What the manifests declared, with the number of the file of each manifest they name.
    fn located_of(
        &self,
        files: &[FilePath],
        names: BTreeSet<RepoPath>,
        packages: Packages,
    ) -> Located;
}
