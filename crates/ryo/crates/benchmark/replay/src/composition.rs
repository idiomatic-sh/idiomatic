//! Compose the verified local TOML source at the replay entry point.
use crate::{capture::Capture, error::ReplayError, outbound::capture::adapters::toml::adapter};
use std::path::Path;

impl Capture {
    /// Verify the manifest and all artifact digests before exposing their bytes.
    ///
    /// # Errors
    ///
    /// Reports unreadable files, invalid provenance, an incorrect digest or missing capture roles.
    pub fn load(path: &Path) -> Result<Self, ReplayError> {
        adapter::read(path).map(Capture::from)
    }
}
