//! Read-only access to verified inputs and reference observations.
use super::{
    artifacts::{Artifacts, CorpusManifest, VerifiedArtifactBytes},
    error::{ReplayError, ReplayProblem},
    operation::{CorpusName, OperationId},
};
use std::path::{Path, PathBuf};

/// Standard real-project corpus matrix loaded from `tools/benchmark/corpora.toml`.
///
/// # Errors
///
/// Reports a malformed or empty embedded `corpora.toml` catalog.
pub fn standard_corpora() -> Result<&'static [CorpusName], ReplayError> {
    crate::composition::standard_corpora()
}

/// Format the capture-level check context for an optional corpus identity.
pub(crate) fn case_context(corpus: Option<CorpusName>) -> String {
    corpus.map_or_else(
        || String::from("case"),
        |name| format!("case corpus={name}"),
    )
}

/// Format the per-sample check context for an optional corpus identity.
pub(crate) fn sample_context(corpus: Option<CorpusName>, sample: usize) -> String {
    corpus.map_or_else(
        || format!("sample={sample}"),
        |name| format!("corpus={name} sample={sample}"),
    )
}

/// Immutable input and expected-output artifacts validated before replay.
#[derive(Debug)]
pub struct Capture(Artifacts);

impl Capture {
    /// Locate the replay manifest within its package-owned capture directory.
    #[must_use = "pass the manifest path to the replay or load it to verify the capture"]
    pub fn manifest(case_dir: &Path) -> PathBuf {
        case_dir.join("case.toml")
    }

    /// Locate every standard corpus manifest declared in `corpora.toml` beneath `subject_dir`.
    ///
    /// # Errors
    ///
    /// Reports a malformed corpus catalog or any standard corpus whose `case.toml` manifest is
    /// absent under `subject_dir`.
    pub fn corpus_manifests(subject_dir: &Path) -> Result<Vec<CorpusManifest>, ReplayError> {
        let manifests: Vec<CorpusManifest> = standard_corpora()?
            .iter()
            .copied()
            .map(|corpus| {
                let name: &str = corpus.into();
                CorpusManifest {
                    corpus,
                    manifest: Self::manifest(&subject_dir.join(name)),
                }
            })
            .collect();
        let missing = crate::composition::missing_manifests(&manifests);
        if !missing.is_empty() {
            let names: Vec<&str> = missing.into_iter().map(Into::into).collect();
            return Err(ReplayError::new(format!(
                "missing required replay corpora under {}: {}",
                subject_dir.display(),
                names.join(", ")
            )));
        }
        Ok(manifests)
    }

    /// Verify the manifest and all artifact digests before exposing their bytes.
    ///
    /// # Errors
    ///
    /// Reports unreadable files, invalid provenance, an incorrect digest or missing capture roles.
    pub fn load(path: &Path) -> Result<Self, ReplayError> {
        crate::composition::load(path).map(Self)
    }

    /// Borrow the typed inventory for internal point and count verification.
    pub(crate) const fn reference(&self) -> &Artifacts {
        &self.0
    }

    /// Read the operation count declared by the capture.
    ///
    /// # Errors
    ///
    /// Reports a capture that omits this operation.
    pub fn operation_count(&self, operation: OperationId) -> Result<u64, ReplayError> {
        let name: &str = operation.into();
        self.0
            .declared_count(operation)
            .map(|count| count.0)
            .ok_or_else(|| ReplayError::new(format!("missing capture count for {name}")))
    }

    /// Read the input when a case declares exactly one input artifact.
    ///
    /// # Errors
    ///
    /// Reports a case whose input must instead be selected by name.
    pub fn only_input(&self) -> Result<&[u8], ReplayError> {
        self.single_artifact().map(|artifact| artifact.0.as_slice())
    }

    /// Resolve exactly one verified input, retaining its checked representation.
    pub(crate) fn single_artifact(&self) -> Result<&VerifiedArtifactBytes, ReplayError> {
        let [name] = self.0.inputs.as_slice() else {
            return Err(ReplayProblem::AmbiguousInput.into());
        };
        self.artifact(name)
    }

    /// Borrow a verified, named artifact in this capture.
    ///
    /// # Errors
    ///
    /// Reports an artifact name that the checked manifest did not declare.
    pub fn file(&self, name: &str) -> Result<&[u8], ReplayError> {
        self.artifact(Path::new(name))
            .map(|artifact| artifact.0.as_slice())
    }

    /// Borrow the checked bytes for a manifest-relative path.
    fn artifact(&self, name: &Path) -> Result<&VerifiedArtifactBytes, ReplayError> {
        self.0
            .files
            .get(name)
            .ok_or_else(|| ReplayError::new(format!("missing capture file {}", name.display())))
    }
}
