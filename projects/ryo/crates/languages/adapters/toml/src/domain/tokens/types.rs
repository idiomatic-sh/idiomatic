//! Closed set of TOML lexical token kinds.

/// Every lexical token emitted by the TOML scanner.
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
    /// Opening bracket of a standard table header `[`.
    StdTableOpen,
    /// Closing bracket of a standard table header `]`.
    StdTableClose,
    /// Opening brackets of an array-of-tables header `[[`.
    ArrayTableOpen,
    /// Closing brackets of an array-of-tables header `]]`.
    ArrayTableClose,
    /// Opening brace of an inline table `{`.
    InlineTableOpen,
    /// Closing brace of an inline table `}`.
    InlineTableClose,
    /// Opening bracket of an array `[`.
    ArrayOpen,
    /// Closing bracket of an array `]`.
    ArrayClose,
    /// Dotted key separator `.`.
    Dot,
    /// Key-value separator `=`.
    Equals,
    /// Value separator `,` in arrays and inline tables.
    Comma,
    /// Unquoted bare key token.
    BareKey,
    /// Single-line basic double-quoted string `"..."`.
    BasicString,
    /// Single-line literal single-quoted string `'...'`.
    LiteralString,
    /// Multiline basic string `"""..."""`.
    MlBasicString,
    /// Multiline literal string `'''...'''`.
    MlLiteralString,
    /// Integer literal token.
    IntegerLit,
    /// Floating-point literal token.
    FloatLit,
    /// Boolean literal token (`true` or `false`).
    BooleanLit,
    /// Date-time, date, or time literal token.
    DatetimeLit,
    /// Line comment `# ...`.
    Comment,
    /// Line ending `\n` or `\r\n`.
    Newline,
    /// Malformed or unrecognized lexical token.
    ErrorLex,
}
