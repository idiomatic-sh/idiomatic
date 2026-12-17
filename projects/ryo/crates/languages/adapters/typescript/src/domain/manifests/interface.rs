//! Contract for classifying manifest-driven source-link demand in TypeScript.
use ryo_language::Instruments as InstrumentsPort;
use ryo_language::Relation;

/// Whether a project request requires linking per-file import notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinksDemand {
    /// At least one source-link relation (`SourceDependency` or `AnalyzedSource`) is requested.
    Needed,
    /// Only package/manifest relations are requested; per-file import linking can be skipped.
    Unneeded,
}

/// Interface classifying manifest-level demand for TypeScript project resolution.
pub(crate) trait ManifestsServicePort: Clone + Send + Sync + 'static {
    /// The project recorder.
    type Instruments: InstrumentsPort;

    /// Answers whether `wanted` requires decoding and linking per-file import notes.
    fn links_demand(&self, wanted: &[Relation]) -> LinksDemand;
}
