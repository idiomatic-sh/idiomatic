//! Compose the verified local TOML source at the replay entry point.
use crate::{artifacts::Artifacts, error::ReplayError, outbound::capture::adapters::toml::adapter};
use std::path::Path;

/// Load the selected TOML representation into the public verified capture.
pub(crate) fn load(path: &Path) -> Result<Artifacts, ReplayError> {
    adapter::read(path)
}

/// Return each standard corpus whose manifest file is missing on disk.
pub(crate) fn missing_manifests(
    manifests: &[crate::artifacts::CorpusManifest],
) -> Vec<crate::operation::CorpusName> {
    adapter::missing_manifests(manifests)
}

/// Return the ordered standard corpora loaded from `corpora.toml`.
pub(crate) fn standard_corpora() -> Result<&'static [crate::operation::CorpusName], ReplayError> {
    adapter::standard_corpora()
}

/// Read the product's frozen single-span wire format.
pub(crate) fn index_input(
    bytes: &crate::artifacts::VerifiedArtifactBytes,
) -> Result<crate::artifacts::IndexArguments, ReplayError> {
    adapter::index_input(bytes)
}
