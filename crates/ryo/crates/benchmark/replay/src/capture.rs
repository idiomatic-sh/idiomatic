//! Read-only access to verified inputs and reference observations.
use super::{
    artifacts::{Artifacts, PointCounts},
    error::ReplayError,
    operation::OperationId,
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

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
        crate::composition::load(path)
    }

    /// Return the manifest identity printed with each sample.
    pub(crate) fn digest(&self) -> &str {
        &self.0.digest
    }

    /// Look up the operation count when this capture includes one.
    pub(crate) fn declared_count(&self, operation: OperationId) -> Option<u64> {
        self.0.operations.get(<&str>::from(operation)).copied()
    }

    /// Compare the complete observed point inventory with the reference.
    pub(crate) fn check_points(
        &self,
        operation: OperationId,
        actual: &BTreeMap<&str, PointCounts>,
    ) -> Result<(), ReplayError> {
        let operation: &str = operation.into();
        let mut expected = BTreeMap::new();
        for record in self
            .0
            .points
            .iter()
            .filter(|point| point.operation == operation)
        {
            if expected
                .insert(record.name.as_str(), record.counts)
                .is_some()
            {
                return Err(ReplayError::new(format!(
                    "duplicate expected point {}",
                    record.name
                )));
            }
        }
        if *actual != expected {
            return Err(ReplayError::new(format!(
                "{operation}: expected points {expected:?}, observed {actual:?}"
            )));
        }
        Ok(())
    }

    /// Read the operation count declared by the capture.
    ///
    /// # Errors
    ///
    /// Reports a capture that omits this operation.
    pub fn operation_count(&self, operation: OperationId) -> Result<u64, ReplayError> {
        let name: &str = operation.into();
        self.declared_count(operation)
            .ok_or_else(|| ReplayError::new(format!("missing capture count for {name}")))
    }

    /// Read the input when a case declares exactly one input artifact.
    ///
    /// # Errors
    ///
    /// Reports a case whose input must instead be selected by name.
    pub fn only_input(&self) -> Result<&[u8], ReplayError> {
        let [name] = self.0.inputs.as_slice() else {
            return Err(ReplayError::new("expected a single input artifact"));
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
    }

    /// Borrow the checked bytes for a manifest-relative path.
    fn artifact(&self, name: &Path) -> Result<&[u8], ReplayError> {
        self.0
            .files
            .get(name)
            .map(Vec::as_slice)
            .ok_or_else(|| ReplayError::new(format!("missing capture file {}", name.display())))
    }
}

impl From<Artifacts> for Capture {
    fn from(artifacts: Artifacts) -> Self {
        Self(artifacts)
    }
}
