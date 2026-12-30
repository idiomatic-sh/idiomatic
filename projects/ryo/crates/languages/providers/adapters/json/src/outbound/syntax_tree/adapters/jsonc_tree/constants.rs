//! Constants for the `jsonc_tree` syntax-tree adapter.

/// Provider behavioral identity digest.
pub(super) const PROVIDER_IDENTITY: &str = "json:jsonc_tree";

/// Initial ancestor stack capacity for lazy O(N) parent-table construction.
pub(super) const PARENT_STACK_INIT_CAP: usize = 32_usize;

/// Maximum scratch UTF-8 bytes retained between string decodes and RFC 6901 pointer formats.
pub(super) const SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Maximum pointer segment entries retained between RFC 6901 pointer resolutions.
pub(super) const SCRATCH_RETAIN_SEGMENTS: usize = 128_usize;

/// UTF-8 Byte Order Mark stripped before parsing when present.
pub(super) const BOM: char = '\u{FEFF}';

/// Default decimal radix for JSON numeric literals.
pub(super) const JSON_DECIMAL_RADIX: i64 = 10_i64;

/// Empty UTF-8 string constant.
pub(super) const EMPTY_TEXT: &str = "";
/// Comma separator used in canonical JSON expression keys.
pub(super) const COMMA_TEXT: &str = ",";
/// Closing bracket used in canonical JSON expression keys.
pub(super) const CLOSE_BRACKET_TEXT: &str = "]";
/// Closing brace used in canonical JSON expression keys.
pub(super) const CLOSE_BRACE_TEXT: &str = "}";
/// Escaped double quote sequence in canonical JSON strings.
pub(super) const ESC_QUOTE: &str = "\\\"";
/// Escaped backslash sequence in canonical JSON strings.
pub(super) const ESC_BACKSLASH: &str = "\\\\";
/// Escaped newline sequence in canonical JSON strings.
pub(super) const ESC_NEWLINE: &str = "\\n";
/// Escaped carriage return sequence in canonical JSON strings.
pub(super) const ESC_CR: &str = "\\r";
/// Escaped tab sequence in canonical JSON strings.
pub(super) const ESC_TAB: &str = "\\t";
/// Number tag prefix in canonical JSON expression keys.
pub(super) const NUM_KEY_PREFIX: &str = "n:";
/// Canonical boolean `true` key spelling.
pub(super) const BOOL_TRUE_KEY: &str = "b:true";
/// Canonical boolean `false` key spelling.
pub(super) const BOOL_FALSE_KEY: &str = "b:false";
/// Canonical `null` key spelling.
pub(super) const NULL_KEY: &str = "null";
/// Literal spelling for `true`.
pub(super) const LIT_TRUE: &str = "true";
/// Literal spelling for `false`.
pub(super) const LIT_FALSE: &str = "false";
/// Literal spelling for `null`.
pub(super) const LIT_NULL: &str = "null";
/// RFC 6901 escaped tilde sequence.
pub(super) const RFC6901_TILDE: &str = "~0";
/// RFC 6901 escaped slash sequence.
pub(super) const RFC6901_SLASH: &str = "~1";
