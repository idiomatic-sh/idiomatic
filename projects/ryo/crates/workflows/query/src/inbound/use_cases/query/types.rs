//! Request and report data types for batch structural query execution.

use super::constants::QUERY_RUN_POINT;
use instrumentation::PointName;
use ryo_operators::direct_match::schema::{DirectHit, ExecutionProfile};

/// Zero-based index into the caller's batch file list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileIndex(pub usize);

/// Repository-relative UTF-8 file path for a batch source entry.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BatchPath(pub String);

/// Raw source bytes for one batch source entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchBytes(pub Vec<u8>);

/// One owned source file submitted for batch structural evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFile {
    /// Repository-relative UTF-8 file path.
    pub path: BatchPath,
    /// Raw file source bytes.
    pub source: BatchBytes,
}

/// Deduplicated structural hits emitted for one file in a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFindings {
    /// Zero-based index of the file in the batch request.
    pub file_index: FileIndex,
    /// Structural findings emitted for this file.
    pub hits: Vec<DirectHit>,
}

/// Whether batch execution records granular `ExecutionProfile` counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileRecording {
    /// Execute without per-stage profiling counters.
    Off,
    /// Record granular RyoQL execution counters across the batch.
    On,
}

/// Profile output produced by a batch query run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordedProfile {
    /// Profiling counters were not requested.
    Off,
    /// Aggregated RyoQL execution counters and stage timings.
    Recorded(Box<ExecutionProfile>),
}

/// Batch evaluation request supplied to `QueryUseCase`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryRequest {
    /// Ordered repository files to evaluate.
    pub files: Vec<SourceFile>,
    /// Whether to record granular execution counters.
    pub recording: ProfileRecording,
}

/// Complete batch evaluation output emitted by `QueryUseCase`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryReport {
    /// Per-file findings in deterministic input order.
    pub files: Vec<FileFindings>,
    /// Optional aggregated execution profile represented as an explicit state.
    pub profile: RecordedProfile,
}

/// Closed instrumentation point vocabulary for batch query execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueryPoint {
    /// Run a batch query across source files.
    Run,
}

impl From<QueryPoint> for PointName {
    fn from(point: QueryPoint) -> Self {
        match point {
            QueryPoint::Run => instrumentation::point_literal(QUERY_RUN_POINT),
        }
    }
}
