//! Public request, report, and provider registration types for `query run`.

pub use ryo_query::inbound::use_cases::query::types::{
    BatchBytes, BatchPath, FileFindings, FileIndex, ProfileRecording, RecordedProfile, SourceFile,
};

/// Named identifier for a registered language provider.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProviderName(pub String);

/// Caller-selected language provider registration descriptor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderDescriptor {
    /// Human-readable provider identifier.
    pub name: ProviderName,
}

/// Ordered collection of caller-selected language providers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderRegistry {
    /// Registered provider descriptors in insertion order.
    pub providers: Vec<ProviderDescriptor>,
}

/// SDK batch execution request over ordered repository source files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRequest {
    /// Ordered repository files to evaluate.
    pub files: Vec<SourceFile>,
    /// Whether to record granular execution counters.
    pub recording: ProfileRecording,
}

/// SDK batch execution report carrying per-file findings and optional execution profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunReport {
    /// Per-file findings in deterministic input order.
    pub files: Vec<FileFindings>,
    /// Optional aggregated execution profile represented as an explicit state.
    pub profile: RecordedProfile,
}
