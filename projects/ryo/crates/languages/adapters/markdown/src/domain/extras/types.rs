//! Trivia extras in Markdown syntax trees.

/// Whitespace and BOM trivia separating Markdown syntax tokens.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Extra {
    /// Horizontal whitespace trivia (spaces or tabs) adjacent to Markdown delimiters.
    Whitespace,
    /// Leading UTF-8 byte order mark (`\u{FEFF}`).
    ByteOrderMark,
}
