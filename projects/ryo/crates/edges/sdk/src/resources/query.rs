//! `query` resource exposing zero-copy batch execution and caller-selected provider registration.

pub use run::errors::RunError;
pub use run::interface::RunEntryServicePort;
pub use run::types::{
    BatchBytes, BatchPath, FileFindings, FileIndex, ProfileRecording, ProviderDescriptor,
    ProviderName, ProviderRegistry, RecordedProfile, RunReport, RunRequest, SourceFile,
};

pub(crate) mod run;
