//! Constants of the `pep621` manifest reading adapter.

use ryo_language::author::types::ManifestName;

/// Manifest filenames recognized by the PEP 621 adapter.
pub(super) const MANIFESTS: &[ManifestName] = &[ManifestName::literal(b"pyproject.toml")];

/// Partial-read cause when a manifest diagnostic lacks a valid byte range in the source text.
pub(super) const NO_VALID_SOURCE_MAPPING: &str = "manifest diagnostic has no valid source mapping";
