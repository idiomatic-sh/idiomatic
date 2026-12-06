//! Records written in the capture manifest.
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Deserialize)]
/// Serialized capture identity, file inventory and reference observations.
pub(super) struct Manifest {
    /// Omitted in the earliest captures. Explicit formats must be supported.
    pub format: Option<u32>,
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
#[serde(deny_unknown_fields)]
/// Point totals recorded before running the candidate.
pub(super) struct Expectation {
    /// Replay case that should emit this point.
    pub operation: String,
    /// Stable production point name.
    pub point: String,
    /// Number of completed calls.
    pub calls: u64,
    /// Caller-defined count names and their reference totals.
    pub counts: Option<BTreeMap<String, u64>>,
    /// Independent outcome totals. The empty default means the case produced none.
    #[serde(default)]
    pub outcomes: BTreeMap<String, u64>,
    /// Historic Ryo capture field, kept at the wire adapter.
    pub rows_in: Option<u64>,
    /// Historic Ryo capture field, kept at the wire adapter.
    pub rows_out: Option<u64>,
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

/// Historic Ryo manifest field for a point's input quantity.
pub(super) const LEGACY_INPUT: &str = "rows_in";
/// Historic Ryo manifest field for a point's output quantity.
pub(super) const LEGACY_OUTPUT: &str = "rows_out";

/// Frozen wire format produced before counts became caller-named.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SpanRecord<'a> {
    /// Source instrumentation point.
    pub point: &'a str,
    /// Number of completions represented by this input.
    pub calls: u64,
    /// Number of rows consumed.
    pub rows_in: u64,
    /// Number of rows produced.
    pub rows_out: u64,
}
