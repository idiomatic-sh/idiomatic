//! The constants of the `package_index` concept: the text its service looks for.

use ryo_language::ManifestName;

/// The manifests this language reads.
pub(crate) const MANIFESTS: &[ManifestName] = &[ManifestName::literal(b"Cargo.toml")];
