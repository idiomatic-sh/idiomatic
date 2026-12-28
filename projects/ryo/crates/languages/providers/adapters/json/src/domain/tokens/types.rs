//! Closed set of JSON and JSONC lexical token kinds.

/// Every lexical token emitted by the JSON/JSONC scanner.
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
    /// Opening brace `{`.
    OpenBrace,
    /// Closing brace `}`.
    CloseBrace,
    /// Opening bracket `[`.
    OpenBracket,
    /// Closing bracket `]`.
    CloseBracket,
    /// Name separator `:`.
    Colon,
    /// Value separator `,`.
    Comma,
    /// Double-quoted string literal token.
    StringLit,
    /// Numeric literal token.
    NumberLit,
    /// Boolean literal token (`true` or `false`).
    BooleanLit,
    /// Null keyword token (`null`).
    NullLit,
    /// Line comment `// ...` (JSONC).
    LineComment,
    /// Block comment `/* ... */` (JSONC).
    BlockComment,
    /// Malformed or unrecognized lexical token.
    ErrorLex,
}
