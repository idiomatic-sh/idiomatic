//! The manifest reading port reads manifest text into repository package declarations. An adapter says which manifest files it claims; each
//! reader borrows the candidate paths from the current project request.

use super::errors::ManifestReadingError;
use crate::domain::packages::types::{Declared, ManifestPath};
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

/// Reads one kind of manifest into what it declares about the repository's packages.
pub(crate) trait ManifestReadingOutboundPort: Send + Sync {
    /// The names of the manifest files the adapter reads.
    fn claims(&self) -> &'static [ManifestName];

    /// The package manifest the facts of `manifest` are about: the manifest itself, unless it describes the package beside it.
    fn about(&self, manifest: &ManifestFile) -> ManifestPath;

    /// What `manifest` declares: member globs select from the current project’s candidate paths.
    fn declared(&self, request: ManifestRequest<'_>) -> Result<Declared, ManifestReadingError>;
}
