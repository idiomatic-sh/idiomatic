//! Constants of the `uv` manifest reading adapter.

use ryo_language::ManifestName;

/// Manifest filenames recognized by the uv adapter.
pub(super) const MANIFESTS: &[ManifestName] = &[ManifestName::literal(b"pyproject.toml")];
