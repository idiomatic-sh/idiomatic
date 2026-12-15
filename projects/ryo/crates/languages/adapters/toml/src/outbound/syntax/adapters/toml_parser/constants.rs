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

/// Stable registration for the parser event pass.
pub(super) const PARSE_EVENTS_POINT: &str =
    "ryo_toml::outbound::syntax::adapters::toml_parser::writer::service::TomlPasses.parse_events";
/// Stable registration for the diagnostic publication pass.
pub(super) const PUBLISH_POINT: &str =
    "ryo_toml::outbound::syntax::adapters::toml_parser::walk::service::TomlPasses.publish";
