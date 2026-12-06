//! Compose the verified local TOML source at the replay entry point.
use crate::{capture::Capture, error::ReplayError, outbound::capture::adapters::toml::adapter};
use std::path::Path;

/// Load the selected TOML representation into the public verified capture.
pub(crate) fn load(path: &Path) -> Result<Capture, ReplayError> {
    adapter::read(path).map(Capture::from)
}
