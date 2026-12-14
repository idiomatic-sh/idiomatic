//! Contract for the `manifests` domain concept.

use ryo_language::{ManifestName, PrimaryFileRole, SourcePath};

/// Operations exposing the manifest names recognized by Rust.
pub(crate) trait ManifestsServicePort {
    /// Returns the manifest basenames recognized by the Rust project reader.
    fn names(&self) -> &'static [ManifestName];
    /// Classify an explicit file path against the manifest names this provider owns.
    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole;
}

/// Compile each manifest dispatch against the Rust project model.
pub(crate) struct RustManifests;
