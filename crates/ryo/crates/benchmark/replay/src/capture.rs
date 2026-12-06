use super::{error::ReplayError, operation::OperationId};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Deserialize)]
struct Manifest {
    corpus_revision: String,
    engine_revision: String,
    files: Vec<Artifact>,
    #[serde(default)]
    points: Vec<Expectation>,
    #[serde(default)]
    operations: BTreeMap<String, u64>,
}

#[derive(Deserialize)]
struct Artifact {
    path: String,
    roles: Vec<String>,
    sha256: String,
}

#[derive(Debug, Deserialize)]
struct Expectation {
    operation: String,
    point: String,
    calls: u64,
    rows_in: u64,
    rows_out: u64,
}

/// Immutable input and expected-output artifacts validated before replay.
#[derive(Debug)]
pub struct Capture {
    points: Vec<Expectation>,
    pub(crate) operations: BTreeMap<String, u64>,
    files: BTreeMap<String, Vec<u8>>,
    input_files: Vec<String>,
    pub(crate) digest: String,
}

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
        let fail = |error: &dyn std::fmt::Display| {
            ReplayError::new(format!("{}: {error}", path.display()))
        };
        let text = fs::read_to_string(path).map_err(|e| fail(&e))?;
        let manifest: Manifest = toml::from_str(&text).map_err(|e| fail(&e))?;
        let digest = format!("{:x}", Sha256::digest(text.as_bytes()));
        if manifest.corpus_revision.trim().is_empty() || manifest.engine_revision.trim().is_empty()
        {
            return Err(fail(&"missing pinned revision"));
        }
        let mut input_files = Vec::new();
        let mut answers = false;
        let mut files = BTreeMap::new();
        let parent = path
            .parent()
            .ok_or_else(|| fail(&"missing capture directory"))?;
        for artifact in manifest.files {
            let relative = Path::new(&artifact.path);
            if relative
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
            {
                return Err(fail(&"artifact path must be relative to its case"));
            }
            let bytes = fs::read(parent.join(relative)).map_err(|e| fail(&e))?;
            if format!("{:x}", Sha256::digest(&bytes)) != artifact.sha256 {
                return Err(fail(&format!("digest mismatch for {}", artifact.path)));
            }
            if artifact.roles.iter().any(|r| r == "input") {
                input_files.push(artifact.path.clone());
            }
            answers |= artifact.roles.iter().any(|r| r == "expected");
            if files.insert(artifact.path, bytes).is_some() {
                return Err(fail(&"duplicate artifact"));
            }
        }
        if input_files.is_empty() || !answers {
            return Err(fail(&"capture requires input and expected artifacts"));
        }
        Ok(Self {
            files,
            input_files,
            digest,
            points: manifest.points,
            operations: manifest.operations,
        })
    }

    pub(crate) fn check_points(
        &self,
        operation: &str,
        actual: BTreeMap<&str, (u64, u64, u64)>,
    ) -> Result<(), ReplayError> {
        let mut expected = BTreeMap::new();
        for record in self.points.iter().filter(|r| r.operation == operation) {
            if expected
                .insert(
                    record.point.as_str(),
                    (record.calls, record.rows_in, record.rows_out),
                )
                .is_some()
            {
                return Err(ReplayError::new(format!(
                    "duplicate expected point {}",
                    record.point
                )));
            }
        }
        if actual != expected {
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
        self.operations
            .get(name)
            .copied()
            .ok_or_else(|| ReplayError::new(format!("missing capture count for {name}")))
    }

    /// Read the input when a case declares exactly one input artifact.
    ///
    /// # Errors
    ///
    /// Reports a case whose input must instead be selected by name.
    pub fn only_input(&self) -> Result<&[u8], ReplayError> {
        let [name] = self.input_files.as_slice() else {
            return Err(ReplayError::new("expected a single input artifact"));
        };
        self.file(name)
    }

    /// Borrow a verified, named artifact in this capture.
    ///
    /// # Errors
    ///
    /// Reports an artifact name that the checked manifest did not declare.
    pub fn file(&self, name: &str) -> Result<&[u8], ReplayError> {
        self.files
            .get(name)
            .map(Vec::as_slice)
            .ok_or_else(|| ReplayError::new(format!("missing capture file {name}")))
    }
}
