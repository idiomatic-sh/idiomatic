//! Contract for classifying manifest-driven source-link demand in Go.

use ryo_language::{ManifestName, Relation};

/// Whether a project request requires linking per-file import notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinksDemand {
    /// At least one source-link relation (`SourceDependency` or `AnalyzedSource`) is requested.
    Needed,
    /// Only package/manifest relations are requested; per-file import linking can be skipped.
    Unneeded,
}

/// Interface classifying manifest-level demand for Go project resolution.
pub(crate) trait Manifests {
    /// Return the recognized Go project manifest names.
    fn names(&self) -> &'static [ManifestName];
    /// Answers whether `wanted` requires decoding and linking per-file import notes.
    fn links_demand(&self, wanted: &[Relation]) -> LinksDemand;
}

/// Static routing plan for manifest readers over Go's linked project model.
pub(crate) struct GoManifests;
