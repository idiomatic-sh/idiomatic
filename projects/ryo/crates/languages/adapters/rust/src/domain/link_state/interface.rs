//! Contract for the `link_state` domain concept.
use crate::domain::packages::types::{Located, Packages};
use crate::domain::paths::types::RepoPathSet;
use ryo_language::author::types::FilePath;

/// Operations provided by the `link_state` domain concept.
pub(crate) trait LinkStateServicePort: Send + Sync {
    /// What the manifests declared, with the number of the file of each manifest they name.
    fn located_of(&self, files: &[FilePath], names: RepoPathSet, packages: Packages) -> Located;
}
