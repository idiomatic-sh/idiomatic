//! Manifest filenames claimed by the Bun adapter.

use ryo_language::ManifestName;

/// The manifest files Bun keeps its catalogs in.
pub(super) const CLAIMS: &[ManifestName] = &[ManifestName::literal(b"package.json")];
