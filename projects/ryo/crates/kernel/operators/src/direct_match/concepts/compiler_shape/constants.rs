//! Constants for shape lowering, glob translation, and screening needle budgets.

/// Total number of kind bits representable in a `KindMask`.
pub(crate) const KIND_MASK_BITS: usize = 1024;
/// Exclusive upper bound of standard 7-bit ASCII byte values.
pub(crate) const ASCII_LIMIT: u8 = 128;
/// Bit shift converting a bit index into a 64-bit word index.
pub(crate) const WORD_SHIFT: u8 = 6;
/// Bit mask extracting the bit offset within a 64-bit word.
pub(crate) const WORD_MASK: u8 = 63;
/// Number of bits per `u64` mask word.
pub(crate) const WORD_BITS: usize = 64;
/// Maximum number of required byte needles retained per shape.
pub(crate) const MAX_NEEDLES: usize = 3;
/// Capacity retention cap for small reusable compiler scratch vectors.
pub(crate) const RETAIN_CAP_SMALL: usize = 32;
/// Capacity retention cap for medium reusable compiler scratch collections.
pub(crate) const RETAIN_CAP_MEDIUM: usize = 64;
/// Capacity retention cap for large reusable compiler byte buffers.
pub(crate) const RETAIN_CAP_LARGE: usize = 256;
/// Maximum number of OR-group branches eligible for necessary-union pushdown.
pub(crate) const MAX_OR_GROUP_BRANCHES: usize = 16;
/// Maximum number of byte alternatives retained in a pushed OR-group union.
pub(crate) const MAX_OR_UNION_WORDS: usize = 64;
/// Maximum number of alternation branches lowered for anchored CI word extraction.
pub(crate) const MAX_CI_WORD_ALTS: usize = 64;
/// Column framing byte prefixed to each encoded tuple-set column.
pub(crate) const TUPLE_COL_TAG: u8 = 0x01;

/// Regex translation for the glob `**/` wildcard.
pub(crate) const GLOB_STAR_STAR_SLASH: &str = "(?:.*/)?";
/// Regex translation for the glob `**` wildcard.
pub(crate) const GLOB_STAR_STAR: &str = ".*";
/// Regex translation for the glob `*` wildcard.
pub(crate) const GLOB_STAR: &str = "[^/]*";
/// Regex translation for the glob `?` wildcard.
pub(crate) const GLOB_QMARK: &str = "[^/]";
/// Regex non-capturing group opener for glob brace alternation.
pub(crate) const GLOB_GROUP_OPEN: &str = "(?:";
/// Regex alternation separator for glob brace alternation.
pub(crate) const GLOB_ALT_SEP: &str = "|";
/// Regex group closer for glob brace alternation.
pub(crate) const GLOB_ALT_CLOSE: &str = ")";

/// Suppression capture group name for a rule list.
pub(crate) const GROUP_LIST: &str = "list";
/// Suppression capture group name for a single rule name.
pub(crate) const GROUP_NAME: &str = "name";
/// Suppression capture group name for an audit marker.
pub(crate) const GROUP_AUDIT: &str = "audit";
/// Suppression capture group name for same-line directives.
pub(crate) const GROUP_SAME: &str = "same";
/// Suppression capture group name for next-line directives.
pub(crate) const GROUP_NEXT: &str = "next";
/// Suppression capture group name for previous-line directives.
pub(crate) const GROUP_PREV: &str = "prev";
/// Suppression capture group name for multi-line directives.
pub(crate) const GROUP_LINES: &str = "lines";
/// Suppression capture group name for file-wide directives.
pub(crate) const GROUP_FILE: &str = "file";
/// Suppression capture group name for file-any directives.
pub(crate) const GROUP_FILE_ANY: &str = "file_any";
/// Suppression capture group name for block disable directives.
pub(crate) const GROUP_DISABLE: &str = "disable";
/// Suppression capture group name for span disable directives.
pub(crate) const GROUP_DISABLE_SPAN: &str = "disable_span";
/// Suppression capture group name for flat disable directives.
pub(crate) const GROUP_DISABLE_FLAT: &str = "disable_flat";
/// Suppression capture group name for block re-enable directives.
pub(crate) const GROUP_ENABLE: &str = "enable";
/// Suppression capture group name for explicit span directives.
pub(crate) const GROUP_SPAN: &str = "span";
