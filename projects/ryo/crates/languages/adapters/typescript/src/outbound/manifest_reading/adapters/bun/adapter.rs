//! The catalogs Bun writes in the root package manifest.
use super::constants::CLAIMS;
use crate::domain::catalogs::interface::CatalogEntries;
use crate::domain::packages::types::{Declared, ManifestPath};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::{Instruments, ManifestFile, ManifestName, PointName};

/// Reads the catalogs a Bun workspace declares in its root package manifest.
#[derive(Debug)]
pub(super) struct ManifestReadingBunAdapter<I, C> {
    /// Kit chosen by the provider composition root.
    instruments: I,
    /// Linked catalogs operations.
    pub(super) catalogs: C,
}

impl<I, C> ManifestReadingBunAdapter<I, C>
where
    I: Instruments,
{
    /// Bind the reader once for all project requests.
    #[must_use = "the reader must be bound into the project"]
    pub(super) const fn new(instruments: I, catalogs: C) -> Self {
        Self {
            instruments,
            catalogs,
        }
    }
}

impl<I: Instruments, C: CatalogEntries + Send + Sync> ManifestReadingOutboundPort
    for ManifestReadingBunAdapter<I, C>
{
    fn claims(&self) -> &'static [ManifestName] {
        CLAIMS
    }

    fn about(&self, manifest: &ManifestFile) -> ManifestPath {
        ManifestPath(manifest.path.as_ref().into())
    }

    fn declared(&self, request: ManifestRequest<'_>) -> Result<Declared, ManifestReadingError> {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingBunAdapter.declared)
            )),
            || self.read(request.manifest),
        )
    }
}
