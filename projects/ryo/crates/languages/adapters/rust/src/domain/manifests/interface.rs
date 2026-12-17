//! Contract for the `manifests` domain concept.

use ryo_language::author::types::ManifestName;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::SourcePath;

/// Operations exposing the manifest names recognized by Rust.
pub(crate) trait ManifestsServicePort {
    /// Returns the manifest basenames recognized by the Rust project reader.
    fn names(&self) -> &'static [ManifestName];
    /// Classify an explicit file path against the manifest names this provider owns.
    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole;
}
