//! Inputs borrowed from one project read.

use ryo_language::author::types::FilePath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

/// A manifest and the project paths available to its workspace globs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ManifestRequest<'a> {
    /// Manifest being interpreted.
    pub manifest: &'a ManifestFile,
    /// File paths in the current request.
    pub candidates: &'a [FilePath],
}
