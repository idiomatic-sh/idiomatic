//! The numbers the `toml_parser` adapter reads with.

/// How deep arrays and inline tables may nest before the parser is told to stop: the limit the `toml` crate reads with, so that the
/// tree and the library's diagnostic stop at the same place.
pub(super) const NESTING: u16 = 80;

/// What the adapter says of bytes that are not UTF-8.
pub(super) const NOT_UTF8: &str =
    "invalid UTF-8: a TOML file is UTF-8 text, and the parser reads it no further";

/// What TOML writes between the digits of a number to group them, which a number's value leaves out.
pub(super) const DIGIT_SEPARATOR: char = '_';

/// Canonical decoded text of a true TOML boolean literal.
pub(super) const TRUE_TEXT: &str = "true";

/// Canonical decoded text of a false TOML boolean literal.
pub(super) const FALSE_TEXT: &str = "false";

/// Maximum parser traversal stack capacity retained in `TomlParserBuffers` across files.
pub(super) const SOFT_CAP_PARSER_STACK: usize = 512;

/// Maximum parser scratch text byte capacity retained in `TomlParserBuffers` across files (`4 KiB`).
pub(super) const SOFT_CAP_PARSER_TEXT_BYTES: usize = 4 * 1024;
