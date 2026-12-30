//! Shared string literals and numeric bounds for `compare_lowerer`.

/// Maximum repeated constant literal byte length expanded during HIR constancy analysis.
pub(super) const MAX_CONST_EXPAND_BYTES: usize = 256_usize;

/// Regex translation for `**/` glob wildcard.
pub(super) const GLOB_ANY_DIR: &str = "(?:.*/)?";

/// Regex translation for `**` glob wildcard.
pub(super) const GLOB_ANY_CHARS: &str = ".*";

/// Regex translation for `*` single-segment glob wildcard.
pub(super) const GLOB_SEG_CHARS: &str = "[^/]*";

/// Regex translation for `?` single-character glob wildcard.
pub(super) const GLOB_SINGLE_CHAR: &str = "[^/]";

/// Non-capturing regex group prefix for glob brace alternatives and glob sets.
pub(super) const GLOB_GROUP_OPEN: &str = "(?:";
