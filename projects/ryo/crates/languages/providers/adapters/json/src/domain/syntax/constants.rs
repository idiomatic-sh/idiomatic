//! Static JSON fixed-name vocabulary and filename recognition constants.

/// Fixed names registered by the JSON provider.
pub(crate) const JSON_FIXED_NAMES: &[&str] = &["true", "false", "null"];

/// Standard JSON file extension.
pub(super) const EXT_JSON: &str = "json";
/// JSON with comments file extension.
pub(super) const EXT_JSONC: &str = "jsonc";
/// VS Code workspace JSONC file extension.
pub(super) const EXT_CODE_WORKSPACE: &str = "code-workspace";
/// Strict JSON web manifest file extension.
pub(super) const EXT_WEBMANIFEST: &str = "webmanifest";
/// Strict GeoJSON file extension.
pub(super) const EXT_GEOJSON: &str = "geojson";
/// Strict TopoJSON file extension.
pub(super) const EXT_TOPOJSON: &str = "topojson";
/// TypeScript config filename prefix allowing JSONC comments and trailing commas.
pub(super) const PREFIX_TSCONFIG: &[u8] = b"tsconfig";
/// JavaScript config filename prefix allowing JSONC comments and trailing commas.
pub(super) const PREFIX_JSCONFIG: &[u8] = b"jsconfig";
