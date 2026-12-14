//! The project references of TypeScript project configuration.

use super::constants::MANIFEST;
use crate::domain::packages::types::{Declared, ManifestPath};
use crate::outbound::manifest_reading::types::ManifestRequest;
use crate::outbound::manifest_reading::{
    errors::ManifestReadingError, interface::ManifestReadingOutboundPort,
};
use ryo_language::{ManifestFile, ManifestName};

/// The manifest files TypeScript's project configuration is written in.
const CLAIMS: &[ManifestName] = &[ManifestName::literal(MANIFEST)];

/// Reads a project configuration's references, extensions and import paths.
#[derive(Debug)]
pub(super) struct ManifestReadingTsconfigAdapter<I, P> {
    /// Kit chosen by the provider composition root.
    instruments: I,
    /// Linked packages operations.
    pub(super) packages: P,
}

impl<I, P> ManifestReadingTsconfigAdapter<I, P>
where
    I: ryo_language::Instruments,
{
    /// Bind the reader once for all project requests.
    #[must_use = "the reader must be bound into the project"]
    pub(super) const fn new(instruments: I, packages: P) -> Self {
        Self {
            instruments,
            packages,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    P: crate::domain::packages::interface::ManifestPathsServicePort + Send + Sync,
> ManifestReadingOutboundPort for ManifestReadingTsconfigAdapter<I, P>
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
                stringify!(ManifestReadingTsconfigAdapter.declared)
            )),
            || self.read(request.manifest),
        )
    }
}
