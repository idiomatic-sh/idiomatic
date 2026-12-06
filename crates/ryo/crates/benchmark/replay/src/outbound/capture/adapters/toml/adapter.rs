//! Verify the manifest's provenance and read its digest-pinned artifacts.
use super::schemas;
use crate::artifacts::{
    Artifacts, Calls, CaptureManifestDigest, PointCounts, RecordedName, RecordedOperation,
    RecordedPoint, VerifiedArtifactBytes,
};
use crate::error::{ReplayError, ReplayProblem};
use sha2::{Digest as _, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path},
};

/// Decode the manifest, check its declarations and verify every artifact digest.
pub(crate) fn read(path: &Path) -> Result<Artifacts, ReplayError> {
    let fail =
        |error: &dyn std::fmt::Display| ReplayError::new(format!("{}: {error}", path.display()));
    let text = fs::read_to_string(path).map_err(|error| fail(&error))?;
    let manifest: schemas::Manifest = toml::from_str(&text).map_err(|error| fail(&error))?;
    let digest = format!("{:x}", Sha256::digest(text.as_bytes()));
    if manifest.corpus_revision.trim().is_empty() || manifest.engine_revision.trim().is_empty() {
        return Err(fail(&ReplayProblem::MissingRevision));
    }
    let mut input_files = Vec::new();
    let mut answers = false;
    let mut files = BTreeMap::new();
    let parent = path
        .parent()
        .ok_or_else(|| fail(&ReplayProblem::MissingDirectory))?;
    for artifact in manifest.files {
        let relative = &artifact.path;
        if relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(fail(&ReplayProblem::NonRelativeArtifact));
        }
        let bytes = fs::read(parent.join(relative)).map_err(|error| fail(&error))?;
        if format!("{:x}", Sha256::digest(&bytes)) != artifact.sha256 {
            return Err(fail(&format!(
                "digest mismatch for {}",
                artifact.path.display()
            )));
        }
        if artifact.roles.contains(&schemas::Role::Input) {
            input_files.push(artifact.path.clone());
        }
        answers |= artifact.roles.contains(&schemas::Role::Expected);
        if files
            .insert(artifact.path, VerifiedArtifactBytes(bytes))
            .is_some()
        {
            return Err(fail(&ReplayProblem::DuplicateArtifact));
        }
    }
    if input_files.is_empty() || !answers {
        return Err(fail(&ReplayProblem::MissingRoles));
    }
    Ok(Artifacts {
        files,
        inputs: input_files,
        digest: CaptureManifestDigest(digest),
        points: manifest
            .points
            .into_iter()
            .map(|point| RecordedPoint {
                operation: RecordedOperation(point.operation),
                name: RecordedName(point.point.into()),
                counts: PointCounts {
                    calls: Calls(point.calls),
                    inputs: point.rows_in.into(),
                    outputs: point.rows_out.into(),
                },
            })
            .collect(),
        operations: manifest
            .operations
            .into_iter()
            .map(|(operation, count)| (RecordedOperation(operation), Calls(count)))
            .collect(),
    })
}
