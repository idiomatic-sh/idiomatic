//! Contract for classifying manifest-driven source-link demand in TypeScript.

use crate::domain::packages::types::Fact;
use ryo_language::{FilePath, ManifestFile, ManifestName, Refused, Relation};

/// Whether a project request requires linking per-file import notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinksDemand {
    /// At least one source-link relation (`SourceDependency` or `AnalyzedSource`) is requested.
    Needed,
    /// Only package/manifest relations are requested; per-file import linking can be skipped.
    Unneeded,
}

/// Interface classifying manifest-level demand for TypeScript project resolution.
pub(crate) trait Manifests {
    /// Answers whether `wanted` requires decoding and linking per-file import notes.
    fn links_demand(&self, wanted: &[Relation]) -> LinksDemand;
}

/// Compile each manifest dispatch against the TypeScript project model.
pub(crate) struct TypeScriptManifests;

/// Static dispatch over the manifest adapters of one TypeScript project request.
pub(crate) trait ManifestReaders: Send + Sync + 'static {
    /// Returns the static list of manifest file basenames claimed by these readers.
    fn manifests(&self) -> &'static [ManifestName];

    /// Reads all claimed `manifests` using `candidates` for workspace-member glob expansion,
    /// recording declared facts in `facts` and refused manifests in `refused`.
    fn read_all(
        &self,
        candidates: &[FilePath],
        manifests: &[ManifestFile],
        facts: &mut Vec<Fact>,
        refused: &mut Vec<Refused>,
    );
}
