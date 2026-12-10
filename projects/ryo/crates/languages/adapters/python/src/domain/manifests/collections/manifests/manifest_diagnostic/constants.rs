//! Stable labels for source-mapped metadata diagnostics.

/// Diagnostic target kind pointing to a byte span inside the manifest.
pub(super) const SPAN: &str = "span";
/// Diagnostic target kind pointing to the manifest file origin.
pub(super) const FILE_ORIGIN: &str = "file-origin";
/// Diagnostic stage for TOML parsing failures.
pub(super) const PARSE: &str = "parse";
/// Diagnostic stage for metadata validation failures.
pub(super) const VALIDATION: &str = "validation";
/// Schema identifier for Python project metadata.
pub(super) const PROJECT_SCHEMA: &str = "python-project-metadata";
/// Diagnostic code for invalid TOML syntax.
pub(super) const INVALID_TOML: &str = "invalid-toml";
/// Diagnostic code for invalid Python project metadata.
pub(super) const INVALID_PROJECT_METADATA: &str = "invalid-project-metadata";
