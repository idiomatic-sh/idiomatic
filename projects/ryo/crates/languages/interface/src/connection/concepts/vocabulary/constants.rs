//! Static fallback string and separator character constants for vocabulary constructors.

/// Fallback empty static string used when a const byte literal is not valid UTF-8.
pub(super) const EMPTY_STR: &str = "";

/// Period character separating segments in dot-delimited spellings.
pub(super) const DOT_SEPARATOR: char = '.';

/// Colon character separating segments in colon-delimited spellings.
pub(super) const COLON_SEPARATOR: char = ':';
