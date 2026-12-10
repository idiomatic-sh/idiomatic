//! Contract for the `manifests` domain concept.

use ryo_language::ManifestName;

/// Operations exposing the manifest names recognized by Rust.
pub(crate) trait Manifests {
    /// Returns the manifest basenames recognized by the Rust project reader.
    fn names(&self) -> &'static [ManifestName];
}
