//! Scalar spellings, compiled text-glob syntax and worker cache limits.
use super::types::ScalarText;
use crate::compare::concepts::glob_pattern::types::{GlobPiece, RegexFragment};
/// Native spelling of a raised flag when compared as text.
pub(super) const TRUE: ScalarText<'static> = ScalarText("true");
/// Native spelling of a lowered flag when compared as text.
pub(super) const FALSE: ScalarText<'static> = ScalarText("false");

/// A whole path segment wildcard that must retain interpreter semantics.
pub(crate) const OPTIONAL_DIRECTORY: GlobPiece<'static> = GlobPiece("**/");
/// Whole-value matching with wildcards spanning line breaks.
pub(crate) const REGEX_START: RegexFragment = RegexFragment("(?s)^");
/// The compiled spelling of the glob's star.
pub(crate) const REGEX_STAR: RegexFragment = RegexFragment(".*");
/// Begin an alternative group without allocating a capture.
pub(crate) const REGEX_GROUP: RegexFragment = RegexFragment("(?:");

/// Maximum number of dynamically compiled patterns cached per tier (`base` / `local`) in one worker.
pub(super) const DYNAMIC_PATTERN_CACHE_CAP: usize = 4096;

/// Page indices retained after clearing an answer slab.
pub(crate) const SOFT_CAP_PAGE_SLOTS: usize = 32;
/// Populated pages retained after clearing an answer slab.
pub(crate) const SOFT_CAP_TESTED_PAGES: usize = 16;
/// Exception bitmaps retained after clearing an answer slab.
pub(crate) const SOFT_CAP_PAGE_EXCEPTIONS: usize = 8;
/// File-local dynamic matchers retained across worker resets.
pub(crate) const SOFT_CAP_DYNAMIC_LOCAL: usize = 64;
