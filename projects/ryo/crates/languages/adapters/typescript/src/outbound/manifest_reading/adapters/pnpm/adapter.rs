//! The packages and catalogs a pnpm workspace declares in YAML, about the package manifest beside it.
use super::constants::MANIFEST;
use crate::domain::catalogs::interface::CatalogEntries;
use crate::domain::packages::constants::PACKAGE;
use crate::domain::packages::interface::ManifestPathsServicePort;
use crate::domain::packages::types::{Declared, ManifestPath, RepositoryPath};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::{Instruments, ManifestFile, ManifestName, PointName};

/// The manifest file a pnpm workspace is declared in.
const CLAIMS: &[ManifestName] = &[ManifestName::literal(MANIFEST)];

/// Reads the members and catalogs of a pnpm workspace.
#[derive(Debug)]
pub(super) struct ManifestReadingPnpmAdapter<I, P, C> {
    /// Kit chosen by the provider composition root.
    instruments: I,
    /// Linked packages operations.
    pub(super) packages: P,
    /// Linked catalogs operations.
    pub(super) catalogs: C,
}

impl<I, P, C> ManifestReadingPnpmAdapter<I, P, C>
where
    I: Instruments,
{
    /// Bind the reader once for all project requests.
    #[must_use = "the reader must be bound into the project"]
    pub(super) const fn new(instruments: I, packages: P, catalogs: C) -> Self {
        Self {
            instruments,
            packages,
            catalogs,
        }
    }
}

impl<I: Instruments, P: ManifestPathsServicePort + Send + Sync, C: CatalogEntries + Send + Sync>
    ManifestReadingOutboundPort for ManifestReadingPnpmAdapter<I, P, C>
{
    fn claims(&self) -> &'static [ManifestName] {
        CLAIMS
    }

    fn about(&self, manifest: &ManifestFile) -> ManifestPath {
        self.packages.relative(
            self.packages
                .directory(RepositoryPath(manifest.path.as_ref())),
            RepositoryPath(PACKAGE),
        )
    }

    fn declared(&self, request: ManifestRequest<'_>) -> Result<Declared, ManifestReadingError> {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingPnpmAdapter.declared)
            )),
            || self.read(request.manifest, request.candidates),
        )
    }
}
