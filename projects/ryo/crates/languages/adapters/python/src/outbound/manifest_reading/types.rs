//! The types of the `manifest_reading` port.

/// Every manifest of a run's repository: what the files a requirements file includes are read from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AvailableManifests(pub Vec<ryo_language::ManifestFile>);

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
    pub declaration: Option<
        Result<crate::domain::packages::types::Declared, super::errors::ManifestReadingError>,
    >,
    /// None means this adapter does not supply the requested metadata validator.
    pub validation: Option<crate::domain::packages::types::Validation>,
    /// Additional files consulted while reading this manifest (such as pip `-r` includes).
    pub consulted: Vec<ryo_language::ProjectDependency>,
}

/// Selected grammar and instrumentation shared by Python manifest formats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ManifestPolicies<I, P, D> {
    /// Package path and requirement syntax.
    pub(crate) packages: P,
    /// Version and checkout policy.
    pub(crate) dependencies: D,
    /// Kit chosen by the provider composition root.
    pub(crate) instruments: I,
}
