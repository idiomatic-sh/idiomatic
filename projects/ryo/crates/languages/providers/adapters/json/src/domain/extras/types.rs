//! Trivia extras in JSON and JSONC syntax trees.

/// Whitespace trivia separating JSON tokens.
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
    /// JSON insignificant whitespace (` `, `\t`, `\r`, `\n`).
    Ws,
}
