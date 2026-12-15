//! Stable names for dictionary measurements.
/// Insert or retrieve one ordinary spelling.
pub(super) const INTERN: &[u8; 14] = b"symbols.intern";
/// Search the live layer for a spelling.
pub(super) const FIND: &[u8; 12] = b"symbols.find";
/// Publish one historical suffix.
pub(super) const PUBLISH: &[u8; 23] = b"symbols.history.publish";
/// Overflow context for an ordinary spelling.
pub(super) const WORD_ID: &str = "word ID";
/// Overflow context for a reserved spelling.
pub(super) const RESERVED_ID: &str = "word id";
