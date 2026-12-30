//! Rust syntax constants for UTF-8 repair and lint directive policy.

/// What a byte that is not part of a character is read as: one byte the lexer reports, so the offsets of the rest do not move.
pub(crate) const UNREADABLE: char = '\u{1}';

/// Aggregate level for warning diagnostics.
pub(crate) const WARNINGS: &str = "warnings";
