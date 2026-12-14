//! Scalar spellings and compiled text-glob syntax.
/// Native spelling of a raised flag when compared as text.
pub(super) const TRUE: super::types::ScalarText<'static> = super::types::ScalarText("true");
/// Native spelling of a lowered flag when compared as text.
pub(super) const FALSE: super::types::ScalarText<'static> = super::types::ScalarText("false");

use crate::compare::concepts::glob_pattern::types::{GlobPiece, RegexFragment};
/// A whole path segment wildcard that must retain interpreter semantics.
pub(crate) const OPTIONAL_DIRECTORY: GlobPiece<'static> = GlobPiece("**/");
/// Whole-value matching with wildcards spanning line breaks.
pub(crate) const REGEX_START: RegexFragment = RegexFragment("(?s)^");
/// The compiled spelling of the glob's star.
pub(crate) const REGEX_STAR: RegexFragment = RegexFragment(".*");
/// Begin an alternative group without allocating a capture.
pub(crate) const REGEX_GROUP: RegexFragment = RegexFragment("(?:");
