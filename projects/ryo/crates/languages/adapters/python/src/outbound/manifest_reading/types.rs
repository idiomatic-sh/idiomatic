//! The types of the `manifest_reading` port.
use super::errors::ManifestReadingError;
use crate::domain::packages::types::{Declared, Validation};
use crate::domain::packages::types::{
    ManifestValidations, MetadataDemand, Package, PythonManifestRefusal,
};
use ryo_language::author::types::ProjectDependency;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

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

/// Number of accepted adapter readings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ManifestReadCount(pub(crate) u64);

/// Accumulated results, without allocating an intermediate list of manifest responses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ManifestReadings {
    /// Diagnostics by file.
    pub(crate) validation: ManifestValidations,
    /// Parsed declarations.
    pub(crate) found: Vec<Package>,
    /// Refusals in manifest order.
    pub(crate) refused: Vec<PythonManifestRefusal>,
    /// Included files needed to reproduce the readings.
    pub(crate) consulted: Vec<ProjectDependency>,
    /// Number of adapter invocations.
    pub(crate) count: ManifestReadCount,
}

/// Metadata needed for a single file. A supporting path can be skipped entirely.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RequestedMetadata(pub(crate) Option<MetadataDemand>);
