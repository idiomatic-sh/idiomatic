//! The types of the `manifest_reading` port.

/// Requirement readers must use the same package and dependency policies as project resolution.
#[derive(Clone, Debug)]
pub(crate) struct RequirementPorts<P, D> {
    /// Interpret project-relative locations and package names.
    pub(crate) packages: P,
    /// Classify pins and checkout references.
    pub(crate) dependencies: D,
}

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
