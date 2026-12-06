//! Verify the manifest's provenance and read its digest-pinned artifacts.
use super::schemas;
use crate::artifacts::{Artifacts, PointCounts, RecordedPoint};
use crate::error::ReplayError;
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
        return Err(fail(&"missing pinned revision"));
    }
    let mut input_files = Vec::new();
    let mut answers = false;
    let mut files = BTreeMap::new();
    let parent = path
        .parent()
        .ok_or_else(|| fail(&"missing capture directory"))?;
    for artifact in manifest.files {
        let relative = &artifact.path;
        if relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(fail(&"artifact path must be relative to its case"));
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
        if files.insert(artifact.path, bytes).is_some() {
            return Err(fail(&"duplicate artifact"));
        }
    }
    if input_files.is_empty() || !answers {
        return Err(fail(&"capture requires input and expected artifacts"));
    }
    Ok(Artifacts {
        files,
        inputs: input_files,
        digest,
        points: manifest
            .points
            .into_iter()
            .map(|point| RecordedPoint {
                operation: point.operation,
                name: point.point,
                counts: PointCounts {
                    calls: point.calls,
                    inputs: point.rows_in,
                    outputs: point.rows_out,
                },
            })
            .collect(),
        operations: manifest.operations,
    })
}
