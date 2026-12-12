//! Package manifests as npm and Yarn write them: name, dependencies and workspaces.

use super::constants::CLAIMS;
use super::schemas::read;
use crate::domain::packages::types::{Declared, ManifestPath};
use crate::outbound::manifest_reading::{
    errors::ManifestReadingError, interface::ManifestReadingPort,
};
use ryo_language::{FilePath, ManifestFile, ManifestName};

/// Reads a package manifest as npm and Yarn write it.
#[derive(Debug)]
pub(crate) struct ManifestReadingNpmAdapter<I> {
    /// Kit chosen by the provider composition root.
    pub(crate) instruments: I,
    /// The manifests of the run, which member globs select from.
    candidates: Vec<FilePath>,
}

impl<I> ManifestReadingNpmAdapter<I> {
    /// The adapter over the manifests of the run.
    #[must_use = "constructs the npm/Yarn manifest reader"]
    pub(crate) fn new(instruments: I, candidates: Vec<FilePath>) -> Self {
        Self {
            instruments,
            candidates,
        }
    }
}

impl<I: ryo_language::Instruments> ManifestReadingPort for ManifestReadingNpmAdapter<I> {
    fn claims(&self) -> &'static [ManifestName] {
        CLAIMS
    }

    fn about(&self, manifest: &ManifestFile) -> ManifestPath {
        ManifestPath(manifest.path.as_ref().into())
    }

    fn declared(&self, manifest: &ManifestFile) -> Result<Declared, ManifestReadingError> {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ManifestReadingNpmAdapter.declared)
            )),
            || read(manifest, &self.candidates),
        )
    }
}
