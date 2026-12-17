//! Constants of the `poetry` manifest reading adapter.

use ryo_language::author::types::ManifestName;

/// Manifest filenames recognized by the Poetry adapter.
pub(super) const MANIFESTS: &[ManifestName] = &[ManifestName::literal(b"pyproject.toml")];

/// The name Poetry gives the dependencies of the package itself.
pub(super) const MAIN: &str = "main";

/// The requirement on the interpreter, which names no package.
pub(super) const INTERPRETER: &str = "python";
