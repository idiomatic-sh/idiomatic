//! Verified artifacts and point counts read from one capture.
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Debug)]
/// Verified bytes, identities and independent expectations for one capture.
pub(crate) struct Artifacts {
    /// Point expectations in manifest order.
    pub points: Vec<RecordedPoint>,
    /// Logical operation counts keyed by case identity.
    pub operations: BTreeMap<String, u64>,
    /// Verified artifact bytes keyed by their relative paths.
    pub files: BTreeMap<PathBuf, Vec<u8>>,
    /// Total input rows.
    pub inputs: Vec<PathBuf>,
    /// SHA-256 of the manifest bytes.
    pub digest: String,
}

#[derive(Debug)]
/// The independent reference observation for a named point.
pub(crate) struct RecordedPoint {
    /// Case that should emit this point.
    pub operation: String,
    /// Stable point name in the production program.
    pub name: String,
    /// The observed call, input and output counts.
    pub counts: PointCounts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Counts reported at a single instrumentation point.
pub(crate) struct PointCounts {
    /// Number of completed calls.
    pub calls: u64,
    /// Total input rows.
    pub inputs: u64,
    /// Total output rows.
    pub outputs: u64,
}
