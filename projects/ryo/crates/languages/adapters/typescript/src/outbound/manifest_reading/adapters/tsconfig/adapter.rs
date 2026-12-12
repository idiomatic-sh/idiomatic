//! The project references of TypeScript project configuration.

use super::constants::MANIFEST;
use super::schemas::read;
use crate::domain::packages::types::{Declared, ManifestPath};
use crate::outbound::manifest_reading::{
    errors::ManifestReadingError, interface::ManifestReadingPort,
};
use ryo_language::{ManifestFile, ManifestName};

/// The manifest files TypeScript's project configuration is written in.
const CLAIMS: &[ManifestName] = &[ManifestName::literal(MANIFEST)];

/// Reads a project configuration's references, extensions and import paths.
#[derive(Debug)]
pub(crate) struct ManifestReadingTsconfigAdapter<I> {
    /// Kit chosen by the provider composition root.
    pub(crate) instruments: I,
}

impl<I: ryo_language::Instruments> ManifestReadingPort for ManifestReadingTsconfigAdapter<I> {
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
                stringify!(ManifestReadingTsconfigAdapter.declared)
            )),
            || read(manifest),
        )
    }
}
