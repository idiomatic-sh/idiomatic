//! Read-only access to verified inputs and reference observations.
use super::{
    artifacts::{Artifacts, VerifiedArtifactBytes},
    error::{ReplayError, ReplayProblem},
    operation::OperationId,
};
use std::path::{Path, PathBuf};

/// Immutable input and expected-output artifacts validated before replay.
#[derive(Debug)]
pub struct Capture(Artifacts);

impl Capture {
    /// Locate the replay manifest within its package-owned capture directory.
    #[must_use = "pass the manifest path to the replay or load it to verify the capture"]
    pub fn manifest(case_dir: &Path) -> PathBuf {
        case_dir.join("case.toml")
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
