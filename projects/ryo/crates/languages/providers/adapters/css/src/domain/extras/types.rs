//! Closed CSS lexical extras outside the CSS Syntax Level 3 token grammar.

/// Extra lexical elements retained alongside CSS Syntax Level 3 nodes and tokens.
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
    /// A CSS block comment (`/* ... */`).
    Comment,
    /// A leading UTF-8 byte order mark (`\u{feff}`).
    ByteOrderMark,
    /// Fallback kind for malformed or unrecognized elements.
    Error,
}
