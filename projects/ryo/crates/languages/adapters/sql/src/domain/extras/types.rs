//! Closed SQL lexical extras (whitespace, newlines, comments, BOM, and error).

/// Extra lexical elements retained alongside SQL productions and tokens.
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
    /// Horizontal whitespace (`Space` or `Tab`).
    Whitespace,
    /// Line break (`\n` or `\r\n`).
    Newline,
    /// Single-line SQL comment (`-- ...` or `# ...`).
    LineComment,
    /// Delimited SQL block comment (`/* ... */`).
    BlockComment,
    /// Leading UTF-8 byte order mark (`\u{feff}`).
    ByteOrderMark,
    /// Malformed or unrecognized lexical span.
    Error,
}
