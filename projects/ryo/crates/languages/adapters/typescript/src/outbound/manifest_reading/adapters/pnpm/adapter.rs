//! The packages and catalogs a pnpm workspace declares in YAML, about the package manifest beside it.

use super::constants::MANIFEST;
use super::schemas::read;
use crate::domain::packages::constants::PACKAGE;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::{Declared, ManifestPath, RepositoryPath};
use crate::outbound::manifest_reading::{
    errors::ManifestReadingError, interface::ManifestReadingPort,
};
use ryo_language::{FilePath, ManifestFile, ManifestName};

/// The manifest file a pnpm workspace is declared in.
const CLAIMS: &[ManifestName] = &[ManifestName::literal(MANIFEST)];

/// Reads the members and catalogs of a pnpm workspace.
#[derive(Debug)]
pub(crate) struct ManifestReadingPnpmAdapter<I> {
    /// Kit chosen by the provider composition root.
    pub(crate) instruments: I,
    /// The manifests of the run, which member globs select from.
    candidates: Vec<FilePath>,
}

impl<I> ManifestReadingPnpmAdapter<I> {
    /// The adapter over the manifests of the run.
    #[must_use = "constructs the pnpm workspace manifest reader"]
    pub(crate) fn new(instruments: I, candidates: Vec<FilePath>) -> Self {
        Self {
            instruments,
            candidates,
        }
    }
}

impl<I: ryo_language::Instruments> ManifestReadingPort for ManifestReadingPnpmAdapter<I> {
    fn claims(&self) -> &'static [ManifestName] {
        CLAIMS
    }

    fn about(&self, manifest: &ManifestFile) -> ManifestPath {
        PackagesService.relative(
            PackagesService.directory(RepositoryPath(manifest.path.as_ref())),
            RepositoryPath(PACKAGE),
        )
    }

    fn declared(&self, manifest: &ManifestFile) -> Result<Declared, ManifestReadingError> {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingPnpmAdapter.declared)
            )),
            || read(manifest, &self.candidates),
        )
    }
}
