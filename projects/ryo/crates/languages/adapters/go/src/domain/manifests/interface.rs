//! Contract for classifying manifest-driven source-link demand in Go.

use ryo_language::{ManifestName, Relation};

use super::types::LinksDemand;

/// Interface classifying manifest-level demand for Go project resolution.
pub(crate) trait Manifests {
    /// Return the recognized Go project manifest names.
    fn names(&self) -> &'static [ManifestName];
    /// Answers whether `wanted` requires decoding and linking per-file import notes.
    fn links_demand(&self, wanted: &[Relation]) -> LinksDemand;
}
