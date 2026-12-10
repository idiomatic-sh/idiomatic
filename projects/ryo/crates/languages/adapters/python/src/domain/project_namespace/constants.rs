//! Stable project namespace vocabulary.

/// Membership state spelling when the imported root is present.
pub(crate) const PRESENT: &str = "present";
/// Membership state spelling when the imported root is absent.
pub(crate) const ABSENT: &str = crate::domain::syntax::constants::ABSENT;
/// Membership state spelling when the imported root cannot be determined.
pub(crate) const UNKNOWN: &str = crate::domain::language::constants::UNKNOWN;
/// Diagnostic explanation when a search entry is unobserved.
pub(crate) const UNKNOWN_CONTEXT: &str =
    "project namespace membership has an unobserved search entry";
/// Diagnostic explanation when project import notes fail to decode.
pub(crate) const UNKNOWN_NOTES: &str = "project import notes could not be decoded";
/// Module file probe suffix.
pub(crate) const MODULE_SUFFIX: &str = crate::domain::module_context::constants::MODULE_SUFFIX;
/// Stub module file probe suffix.
pub(crate) const STUB_SUFFIX: &str = crate::domain::module_context::constants::STUB_SUFFIX;
/// Directory probe suffix (no trailing extension).
pub(crate) const DIRECTORY_SUFFIX: &str = "";
/// Regular package initializer probe suffix.
pub(crate) const INIT_SUFFIX: &str = "/__init__.py";
/// Stub package initializer probe suffix.
pub(crate) const STUB_INIT_SUFFIX: &str = "/__init__.pyi";
