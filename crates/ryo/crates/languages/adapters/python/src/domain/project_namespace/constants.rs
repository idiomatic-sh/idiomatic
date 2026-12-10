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
