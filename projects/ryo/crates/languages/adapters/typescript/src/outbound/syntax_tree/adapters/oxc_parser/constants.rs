//! Lexical forms used to recognize constructor and escape syntax.
/// Global objects with a standard regular expression constructor.
pub(super) const GLOBAL_OBJECTS: &[&str] = &["globalThis", "global", "window"];
/// Hexadecimal character escape prefix.
pub(super) const CHARACTER_HEX_PREFIX: &str = "\\x";
/// Unicode character escape prefix.
pub(super) const CHARACTER_UNICODE_PREFIX: &str = "\\u";
/// Upper bound for a retained arena chunk.
pub(super) const ALLOCATOR_RETAIN_BYTES: usize = 256 * 1024;
/// Quoted body passed to the constructor parser for omitted arguments.
pub(super) const OMITTED_BODY: &str = "\"\"";
