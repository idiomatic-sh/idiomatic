//! Compose the verified local TOML source at the replay entry point.
use crate::{artifacts::Artifacts, error::ReplayError, outbound::capture::adapters::toml::adapter};
use std::path::Path;

/// Load the selected TOML representation into the public verified capture.
pub(crate) fn load(path: &Path) -> Result<Artifacts, ReplayError> {
    adapter::read(path)
}
