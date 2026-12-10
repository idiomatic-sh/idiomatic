//! The names of the `pipenv` adapter: the file it reads.

use ryo_language::ManifestName;

/// The files Pipenv keeps its requirements in.
pub(super) const MANIFESTS: &[ManifestName] = &[ManifestName::literal(b"Pipfile")];
