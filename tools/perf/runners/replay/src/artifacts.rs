//! Verified artifacts and point counts read from one capture.
use crate::operation::{CorpusName, OperationId};
use std::{borrow::Borrow, collections::BTreeMap, fmt, path::PathBuf};

/// One standard corpus identity paired with its `case.toml` manifest path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorpusManifest {
    /// Standard corpus name from `corpora.toml`.
    pub corpus: CorpusName,
    /// Path to the corpus's `case.toml` manifest.
    pub manifest: PathBuf,
}

#[derive(Debug)]
/// Verified bytes, identities and independent expectations for one capture.
pub(crate) struct Artifacts {
    /// Point expectations in manifest order.
    pub points: Vec<RecordedPoint>,
    /// Logical operation counts keyed by case identity.
    pub operations: BTreeMap<RecordedOperation, Calls>,
    /// Required output comparisons for each declared operation.
    pub expected_outputs: BTreeMap<RecordedOperation, ExpectedOutputs>,
    /// Canonical production files for independently selected component operations.
    pub components: BTreeMap<RecordedOperation, PathBuf>,
    /// Named production clocks whose single span must enclose all measured calls.
    pub entry_clocks: BTreeMap<RecordedOperation, RecordedName>,
    /// One sequential production call per logical operation.
    pub batch_clocks: BTreeMap<RecordedOperation, RecordedName>,
    /// Verified artifact bytes keyed by their relative paths.
    pub files: BTreeMap<PathBuf, VerifiedArtifactBytes>,
    /// Input paths in manifest order.
    pub inputs: Vec<PathBuf>,
    /// SHA-256 of the manifest bytes.
    pub digest: CaptureManifestDigest,
}

#[derive(Debug)]
/// The independent reference observation for a named point.
pub(crate) struct RecordedPoint {
    /// Case that should emit this point.
    pub operation: RecordedOperation,
    /// Stable point name in the production program.
    pub name: RecordedName,
    /// The observed call, input and output counts.
    pub counts: PointCounts,
}

#[derive(Debug, Default, PartialEq, Eq)]
/// Counts reported at a single instrumentation point.
pub(crate) struct PointCounts {
    /// Number of completed calls.
    pub calls: Calls,
    /// Inclusive totals for the names supplied by the producer.
    pub named: BTreeMap<RecordedName, ObservationAmount>,
    /// Occurrences of each named outcome at this point.
    pub outcomes: BTreeMap<RecordedName, Calls>,
}

/// Quantity assigned to a caller-defined logical counter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ObservationAmount(u64);

impl From<u64> for ObservationAmount {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<ObservationAmount> for u64 {
    fn from(value: ObservationAmount) -> Self {
        value.0
    }
}

impl fmt::Display for ObservationAmount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// Output comparisons required by one pinned case, independent of the timing points.
#[derive(Debug)]
pub(crate) struct ExpectedOutputs(pub std::collections::BTreeSet<String>);

/// Stable case identity read from a capture manifest.
#[derive(Debug, Ord, PartialOrd, Eq, PartialEq)]
pub(crate) struct RecordedOperation(pub String);

impl Borrow<str> for RecordedOperation {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// Recorded point identity, borrowed from instrumentation or owned by a loaded capture.
#[derive(Clone, Debug, Ord, PartialOrd, Eq, PartialEq)]
pub(crate) struct RecordedName(pub std::borrow::Cow<'static, str>);

impl fmt::Display for RecordedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Number of observed calls or logical operations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Calls(pub u64);

impl fmt::Display for Calls {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

/// Bytes that passed the digest check for a declared artifact.
#[derive(Debug)]
pub(crate) struct VerifiedArtifactBytes(pub Vec<u8>);

/// Hexadecimal SHA-256 of the capture manifest.
#[derive(Debug)]
pub(crate) struct CaptureManifestDigest(pub String);

impl fmt::Display for CaptureManifestDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Artifacts {
    /// Look up the operation count when this capture includes one.
    pub(crate) fn declared_count(&self, operation: OperationId) -> Option<Calls> {
        self.operations.get(<&str>::from(operation)).copied()
    }
}

/// Input values retained from the reference's single index-build event.
pub(crate) struct IndexArguments {
    /// Production point.
    pub point: RecordedName,
    /// Completed calls.
    pub calls: Calls,
    /// Number of rows entering the operation.
    pub rows_in: ObservationAmount,
    /// Number of rows returned.
    pub rows_out: ObservationAmount,
}
