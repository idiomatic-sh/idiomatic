//! Constants for the `toml_tree` syntax-tree adapter.

/// Behavioral identity digest for the canonical TOML adapter.
pub(super) const PROVIDER_IDENTITY: &str = "toml:toml_tree";

/// Initial preorder stack capacity for typical TOML document nesting depths.
pub(super) const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Maximum structural nesting depth accepted by `toml_parser::parser::RecursionGuard`.
pub(super) const MAX_NESTING_DEPTH: u32 = 128_u32;

/// Retained node-buffer capacity between files in worker-local storage.
pub(super) const ARENA_RETAIN_NODES: usize = 4_096_usize;

/// Retained decoded-text capacity in bytes between files in worker-local storage.
pub(super) const ARENA_RETAIN_TEXT_BYTES: usize = 65_536_usize;

/// Maximum retained capacity for per-file scratch buffers.
pub(super) const SCRATCH_RETAIN_BYTES: usize = 4_096_usize;

/// Maximum retained segment-stack slots for path materialization.
pub(super) const SCRATCH_RETAIN_SEGMENTS: usize = 128_usize;

/// UTF-8 Byte Order Mark stripped before parsing when present.
pub(super) const BOM: char = '\u{FEFF}';

/// Default decimal radix for TOML numeric literals.
pub(super) const DECIMAL_RADIX: i64 = 10_i64;

/// Empty UTF-8 string constant.
pub(super) const EMPTY_TEXT: &str = "";
/// Boolean `true` spelling.
pub(super) const LIT_TRUE: &str = "true";
/// Boolean `false` spelling.
pub(super) const LIT_FALSE: &str = "false";
/// Escaped double quote in canonical keys.
pub(super) const ESC_QUOTE: &str = "\\\"";
/// Escaped backslash in canonical keys.
pub(super) const ESC_BACKSLASH: &str = "\\\\";
/// Escaped newline in canonical keys.
pub(super) const ESC_NEWLINE: &str = "\\n";
/// Escaped carriage return in canonical keys.
pub(super) const ESC_CR: &str = "\\r";
/// Escaped tab in canonical keys.
pub(super) const ESC_TAB: &str = "\\t";
/// Canonical float prefix.
pub(super) const FLOAT_KEY_PREFIX: &str = "f:";
/// Canonical boolean `true` key.
pub(super) const BOOL_TRUE_KEY: &str = "b:true";
/// Canonical boolean `false` key.
pub(super) const BOOL_FALSE_KEY: &str = "b:false";
/// Canonical datetime prefix.
pub(super) const DATETIME_KEY_PREFIX: &str = "d:";
/// Canonical key prefix.
pub(super) const KEY_PREFIX: &str = "k:";
/// Closing bracket punctuation.
pub(super) const CLOSE_BRACKET_TEXT: &str = "]";
/// Closing brace punctuation.
pub(super) const CLOSE_BRACE_TEXT: &str = "}";
/// Comma punctuation.
pub(super) const COMMA_TEXT: &str = ",";
