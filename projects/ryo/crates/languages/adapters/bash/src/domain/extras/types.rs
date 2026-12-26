//! Lexical trivia elements outside concrete Bash grammar productions.

/// Extra lexical elements not represented as tree-sitter grammar nodes.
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
    /// Spaces, tabs, and line breaks separating tokens.
    Whitespace,
}
