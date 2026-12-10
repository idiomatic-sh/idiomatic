//! Failures reported by capture validation and replay.
/// Invalid capture, collector configuration or replay result.
#[derive(Debug)]
pub struct ReplayError(String);

impl ReplayError {
    /// Describe the failed expectation or operation.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl From<std::io::Error> for ReplayError {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ReplayError {}

/// A failed structural requirement on a capture or replay selection.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ReplayProblem {
    /// Explicit manifest version exceeds the supported input contract.
    UnsupportedFormat,
    /// A corpus or engine revision was absent.
    MissingRevision,
    /// The manifest has no parent to resolve relative artifacts.
    MissingDirectory,
    /// An artifact path leaves the capture directory.
    NonRelativeArtifact,
    /// The same artifact was declared twice.
    DuplicateArtifact,
    /// A manifest omitted a required artifact role.
    MissingRoles,
    /// The single-input accessor requires exactly one declared input.
    AmbiguousInput,
    /// An observed counter was omitted, duplicated or overflowed its representation.
    InvalidCountSet,
    /// The historic index-build record disagrees with its declared call.
    InvalidIndexSpan,
    /// Observations appeared in a workload using the silent adapter.
    UnexpectedObservations,
    /// An unwinding payload did not contain readable text.
    NonTextPanic,
    /// No registered workload matched the requested selection.
    NoCases,
    /// The embedded `corpora.toml` catalog is malformed, empty, or contains invalid entries.
    InvalidCorpusCatalog,
}

impl std::fmt::Display for ReplayProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.description())
    }
}

impl ReplayProblem {
    /// Human-readable description of this structural failure.
    pub(crate) const fn description(self) -> &'static str {
        match self {
            Self::UnsupportedFormat => "unsupported capture format",
            Self::MissingRevision => "missing pinned revision",
            Self::MissingDirectory => "missing capture directory",
            Self::NonRelativeArtifact => "artifact path must be relative to its case",
            Self::DuplicateArtifact => "duplicate artifact",
            Self::MissingRoles => "capture requires input and expected artifacts",
            Self::AmbiguousInput => "expected a single input artifact",
            Self::InvalidCountSet => "duplicate, missing or overflowing named count at a point",
            Self::InvalidIndexSpan => "expected one completed Ryo table index-build call",
            Self::UnexpectedObservations => "unexpected observations in a quiet workload",
            Self::NonTextPanic => "non-text panic",
            Self::NoCases => "no replay cases matched",
            Self::InvalidCorpusCatalog => "invalid embedded corpora.toml catalog",
        }
    }
}

impl From<ReplayProblem> for ReplayError {
    fn from(problem: ReplayProblem) -> Self {
        Self::new(problem.to_string())
    }
}
