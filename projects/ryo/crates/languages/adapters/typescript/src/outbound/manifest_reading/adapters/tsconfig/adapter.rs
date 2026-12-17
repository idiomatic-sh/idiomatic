//! The project references of TypeScript project configuration.
use super::constants::MANIFEST;
use crate::domain::packages::interface::ManifestPathsServicePort;
use crate::domain::packages::types::{Declared, ManifestPath};
use crate::outbound::manifest_reading::errors::ManifestReadingError;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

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
    I: Instruments,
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

impl<I: Instruments, P: ManifestPathsServicePort + Send + Sync> ManifestReadingOutboundPort
    for ManifestReadingTsconfigAdapter<I, P>
{
    fn claims(&self) -> &'static [ManifestName] {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ManifestReadingTsconfigAdapter.claims)
        )));
        let result = { CLAIMS };
        self.instruments.leave(start, &[]);
        result
    }

    fn about(&self, manifest: &ManifestFile) -> ManifestPath {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ManifestReadingTsconfigAdapter.about)
        )));
        let result = { ManifestPath(manifest.path.as_ref().into()) };
        self.instruments.leave(start, &[]);
        result
    }

    fn declared(&self, request: ManifestRequest<'_>) -> Result<Declared, ManifestReadingError> {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ManifestReadingTsconfigAdapter.declared)
        )));
        let result = self.read(request.manifest);
        self.instruments.leave(start, &[]);
        result
    }
}
