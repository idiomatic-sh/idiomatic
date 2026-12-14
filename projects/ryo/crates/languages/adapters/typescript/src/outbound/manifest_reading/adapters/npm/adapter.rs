//! Package manifests as npm and Yarn write them: name, dependencies and workspaces.

use super::constants::CLAIMS;
use crate::domain::packages::types::{Declared, ManifestPath};
use crate::outbound::manifest_reading::types::ManifestRequest;
use crate::outbound::manifest_reading::{
    errors::ManifestReadingError, interface::ManifestReadingOutboundPort,
};
use ryo_language::{ManifestFile, ManifestName};

/// Reads a package manifest as npm and Yarn write it.
#[derive(Debug)]
pub(super) struct ManifestReadingNpmAdapter<I, P, C, R> {
    /// Kit chosen by the provider composition root.
    instruments: I,
    /// Linked packages operations.
    pub(super) packages: P,
    /// Linked catalogs operations.
    pub(super) catalogs: C,
    /// Dependency parser for the npm requirement tables.
    pub(super) requirements: R,
}

impl<I, P, C, R> ManifestReadingNpmAdapter<I, P, C, R>
where
    I: ryo_language::Instruments,
{
    /// Bind the reader once for all project requests.
    #[must_use = "the reader must be bound into the project"]
    pub(super) const fn new(instruments: I, packages: P, catalogs: C, requirements: R) -> Self {
        Self {
            instruments,
            packages,
            catalogs,
            requirements,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    R: crate::domain::catalogs::interface::ReadRequirements + Send + Sync,
    P: crate::domain::packages::interface::ManifestPathsServicePort + Send + Sync,
    C: crate::domain::catalogs::interface::CatalogEntries + Send + Sync,
> ManifestReadingOutboundPort for ManifestReadingNpmAdapter<I, P, C, R>
{
    fn claims(&self) -> &'static [ManifestName] {
        CLAIMS
    }

    fn about(&self, manifest: &ManifestFile) -> ManifestPath {
        ManifestPath(manifest.path.as_ref().into())
    }

    fn declared(&self, request: ManifestRequest<'_>) -> Result<Declared, ManifestReadingError> {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingNpmAdapter.declared)
            )),
            || self.read(request.manifest, request.candidates),
        )
    }
}
