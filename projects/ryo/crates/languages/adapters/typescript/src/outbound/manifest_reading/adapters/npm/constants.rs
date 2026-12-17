//! Manifest filenames claimed by the npm/Yarn adapter.

use ryo_language::author::types::ManifestName;

/// The manifest files npm and Yarn write.
pub(super) const CLAIMS: &[ManifestName] = &[ManifestName::literal(b"package.json")];
