//! Static TOML fixed-name vocabulary and filename recognition constants.

/// Fixed names registered by the TOML provider.
pub(crate) const TOML_FIXED_NAMES: &[&str] = &[
    "true", "false", "inf", "+inf", "-inf", "nan", "+nan", "-nan",
];

/// Standard TOML file extension.
pub(super) const EXT_TOML: &str = "toml";
/// Known Cargo lockfile filename formatted as TOML.
pub(super) const FILE_CARGO_LOCK: &str = "Cargo.lock";
/// Known uv lockfile filename formatted as TOML.
pub(super) const FILE_UV_LOCK: &str = "uv.lock";
/// Known Poetry lockfile filename formatted as TOML.
pub(super) const FILE_POETRY_LOCK: &str = "poetry.lock";
/// Known Pipenv manifest filename formatted as TOML.
pub(super) const FILE_PIPFILE: &str = "Pipfile";
