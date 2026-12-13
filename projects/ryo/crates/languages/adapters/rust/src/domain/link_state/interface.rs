//! Contract for the `link_state` domain concept.

use crate::domain::packages::types::{Located, Packages};
use crate::domain::paths::types::RepoPath;
use std::collections::BTreeMap;

/// Operations provided by the `link_state` domain concept.
pub(crate) trait LinkState {
    /// What the manifests declared, with the number of the file of each manifest they name.
    fn located_of(
        &self,
        listed: &BTreeMap<RepoPath, ryo_language::FileId>,
        packages: &Packages,
    ) -> Located;
}
