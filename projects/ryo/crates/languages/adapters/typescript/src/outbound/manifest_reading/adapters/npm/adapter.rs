//! Package manifests as npm and Yarn write them: name, dependencies and workspaces.
use super::constants::CLAIMS;
use crate::domain::catalogs::interface::CatalogEntriesServicePort;
use crate::domain::packages::interface::ManifestPathsServicePort;
use crate::domain::packages::types::{Declared, ManifestPath};
use crate::domain::requirements::interface::RequirementsServicePort;
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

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
    I: Instruments,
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
    I: Instruments,
    R: RequirementsServicePort + Send + Sync,
    P: ManifestPathsServicePort + Send + Sync,
    C: CatalogEntriesServicePort + Send + Sync,
> ManifestReadingOutboundPort for ManifestReadingNpmAdapter<I, P, C, R>
{
    fn claims(&self) -> &'static [ManifestName] {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ManifestReadingNpmAdapter.claims)
        )));
        let result = { CLAIMS };
        self.instruments.leave(start, &[]);
        result
    }

    fn about(&self, manifest: &ManifestFile) -> ManifestPath {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ManifestReadingNpmAdapter.about)
        )));
        let result = { ManifestPath(manifest.path.as_ref().into()) };
        self.instruments.leave(start, &[]);
        result
    }

    fn declared(&self, request: ManifestRequest<'_>) -> Result<Declared, ManifestReadingError> {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ManifestReadingNpmAdapter.declared)
        )));
        let result = self.read(request.manifest, request.candidates);
        self.instruments.leave(start, &[]);
        result
    }
}
