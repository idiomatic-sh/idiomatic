//! The names of this module: the text it says.

/// The text `py`.
pub(super) const PYTHON_EXTENSION: &str = "py";

/// The text `pyi`.
pub(super) const STUB_EXTENSION: &str = crate::domain::language::constants::STUB_EXTENSION;

/// The text `module marker cannot be expressed from run root`.
pub(super) const MODULE_MARKER_CANNOT_BE_EXPRESSED_FROM_RUN_ROOT: &str =
    "module marker cannot be expressed from run root";

/// The text `module marker path is not UTF-8`.
pub(super) const MODULE_MARKER_PATH_IS_NOT_UTF_8: &str = "module marker path is not UTF-8";

/// The text `known module lacks source/package basenames`.
pub(super) const KNOWN_MODULE_LACKS_SOURCE_PACKAGE_BASENAMES: &str =
    "known module lacks source/package basenames";

/// The text `unresolved module context observation`.
pub(super) const UNRESOLVED_MODULE_CONTEXT_OBSERVATION: &str =
    "unresolved module context observation";

/// Slash separator for canonical relative dependency paths.
pub(super) const PATH_SEPARATOR: &str = "/";
