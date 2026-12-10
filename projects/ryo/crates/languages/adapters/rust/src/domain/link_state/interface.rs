//! Contract for the `link_state` domain concept.

use crate::domain::packages::types::{Located, Packages};
use ryo_language::FilePath;

/// Operations provided by the `link_state` domain concept.
pub(crate) trait LinkState {
    /// What the manifests declared, with the number of the file of each manifest they name.
    fn located_of(&self, files: &[FilePath], packages: &Packages) -> Located;
}
