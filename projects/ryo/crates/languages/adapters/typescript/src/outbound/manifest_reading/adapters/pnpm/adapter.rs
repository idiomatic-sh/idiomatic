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
pub(crate) struct ManifestReadingPnpmAdapter {
    /// The manifests of the run, which member globs select from.
    candidates: Vec<FilePath>,
}

impl ManifestReadingPnpmAdapter {
    /// The adapter over the manifests of the run.
    #[must_use = "constructs the pnpm workspace manifest reader"]
    pub(crate) fn new(candidates: Vec<FilePath>) -> Self {
        Self { candidates }
    }
}

impl ManifestReadingPort for ManifestReadingPnpmAdapter {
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
        read(manifest, &self.candidates)
    }
}
