//! What the postcard check store adapter is configured with.

use crate::outbound::check_store::types::Build;

/// The postcard check store adapter's settings: the values and parts its
/// composition chooses.
#[derive(Debug)]
pub(crate) struct CheckStorePostcardSettings {
    /// The directory shared by the report and its diagnostics.
    pub directory: std::path::PathBuf,
    /// The build that runs: a store another build wrote reads as empty.
    pub build: Build,
}
