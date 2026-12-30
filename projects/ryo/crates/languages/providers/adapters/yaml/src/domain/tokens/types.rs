//! Closed set of YAML 1.2 lexical tokens and comment trivia.

/// Lexical tokens emitted for YAML syntax trees.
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
pub(crate) enum Token {
    /// Document start marker `---`.
    DocStart,
    /// Document end marker `...`.
    DocEnd,
    /// Opening brace `{`.
    LBrace,
    /// Closing brace `}`.
    RBrace,
    /// Opening bracket `[`.
    LBracket,
    /// Closing bracket `]`.
    RBracket,
    /// Mapping colon `:`.
    Colon,
    /// Flow separator `,`.
    Comma,
    /// Sequence indicator `-`.
    Dash,
    /// Explicit key indicator `?`.
    Question,
    /// Anchor indicator `&`.
    Ampersand,
    /// Alias indicator `*`.
    Star,
    /// Literal block scalar indicator `|`.
    Pipe,
    /// Folded block scalar indicator `>`.
    Greater,
    /// Single quote `'`.
    SingleQuote,
    /// Double quote `"`.
    DoubleQuote,
    /// Line comment `# ...`.
    Comment,
    /// Generic punctuation token.
    PunctLex,
    /// Malformed or unrecognized lexical token.
    ErrorLex,
}
