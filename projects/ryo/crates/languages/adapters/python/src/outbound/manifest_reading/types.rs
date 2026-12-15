//! The types of the `manifest_reading` port.
use super::errors::ManifestReadingError;
use crate::domain::packages::types::{Declared, Validation};
use ryo_language::{ManifestFile, ProjectDependency};

/// Every manifest of a run's repository: what the files a requirements file includes are read from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AvailableManifests(pub Vec<ManifestFile>);

/// Whether an adapter reads a file as one of its manifests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Claim {
    /// It does.
    Reads,
    /// It does not.
    Skips,
}

/// Results of one requested manifest read, with independent projection, validation, and consulted files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ManifestRead {
    /// None means projection was not requested. A requested projection is independently successful or refused.
    pub declaration: Option<Result<Declared, ManifestReadingError>>,
    /// None means this adapter does not supply the requested metadata validator.
    pub validation: Option<Validation>,
    /// Additional files consulted while reading this manifest (such as pip `-r` includes).
    pub consulted: Vec<ProjectDependency>,
}
