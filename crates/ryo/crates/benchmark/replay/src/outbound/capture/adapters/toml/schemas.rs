//! Records written in the capture manifest.
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Deserialize)]
/// Serialized capture identity, file inventory and reference observations.
pub(super) struct Manifest {
    /// Source revision of the real project.
    pub corpus_revision: String,
    /// Engine revision that recorded the observations.
    pub engine_revision: String,
    /// Files included in this capture.
    pub files: Vec<Artifact>,
    #[serde(default)]
    /// Reference measurements keyed by case and point.
    pub points: Vec<Expectation>,
    #[serde(default)]
    /// Number of logical operations per case.
    pub operations: BTreeMap<String, u64>,
}

#[derive(Deserialize)]
/// One manifest entry for a captured file.
pub(super) struct Artifact {
    /// Path relative to the manifest directory.
    pub path: PathBuf,
    /// Uses assigned to these bytes.
    pub roles: Vec<Role>,
    /// Hexadecimal SHA-256 of the file bytes.
    pub sha256: String,
}

#[derive(Debug, Deserialize)]
/// Point totals recorded before running the candidate.
pub(super) struct Expectation {
    /// Replay case that should emit this point.
    pub operation: String,
    /// Stable production point name.
    pub point: String,
    /// Number of completed calls.
    pub calls: u64,
    /// Total input rows.
    pub rows_in: u64,
    /// Total output rows.
    pub rows_out: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
/// Declared purpose of an artifact.
pub(super) enum Role {
    /// Input supplied during preparation.
    Input,
    /// Oracle produced by the reference.
    Expected,
    #[serde(other)]
    /// Additional metadata that satisfies neither required role.
    Other,
}
