//! Extra Go syntax kinds not named as AST productions or lexical tokens in `tree-sitter-go`.

/// Syntax element kinds outside named Go productions and lexical tokens.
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
    /// Whitespace gaps between tokens.
    Whitespace,
    /// Unparsed or recovered error span.
    Error,
}
