//! Closed CSS Syntax Level 3 lexical token kinds in standard specification order.

/// Lexical token emitted by CSS Syntax Level 3 tokenization.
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
#[repr(u16)]
pub(crate) enum Token {
    /// `<ident-token>`, e.g. `color`, `div`.
    #[strum(serialize = "ident-token")]
    Ident,
    /// `<function-token>`, e.g. `rgb(`.
    #[strum(serialize = "function-token")]
    Function,
    /// `<at-keyword-token>`, e.g. `@media`.
    #[strum(serialize = "at-keyword-token")]
    AtKeyword,
    /// `<hash-token>`, e.g. `#main`, `#fff`.
    #[strum(serialize = "hash-token")]
    Hash,
    /// `<string-token>`, e.g. `"utf-8"`.
    #[strum(serialize = "string-token")]
    String,
    /// `<bad-string-token>`, an unescaped newline inside a string.
    #[strum(serialize = "bad-string-token")]
    BadString,
    /// `<url-token>`, an unquoted `url(...)`.
    #[strum(serialize = "url-token")]
    Url,
    /// `<bad-url-token>`, a malformed unquoted `url(...)`.
    #[strum(serialize = "bad-url-token")]
    BadUrl,
    /// `<delim-token>`, a single delimiter code point such as `.`, `>`, `!`.
    #[strum(serialize = "delim-token")]
    Delim,
    /// `<number-token>`, e.g. `0`, `1.5`.
    #[strum(serialize = "number-token")]
    Number,
    /// `<percentage-token>`, e.g. `50%`.
    #[strum(serialize = "percentage-token")]
    Percentage,
    /// `<dimension-token>`, e.g. `10px`, `90deg`.
    #[strum(serialize = "dimension-token")]
    Dimension,
    /// `<unicode-range-token>`, e.g. `U+0-7F`.
    #[strum(serialize = "unicode-range-token")]
    UnicodeRange,
    /// `<whitespace-token>`.
    #[strum(serialize = "whitespace-token")]
    Whitespace,
    /// `<CDO-token>`, `<!--`.
    #[strum(serialize = "cdo-token")]
    Cdo,
    /// `<CDC-token>`, `-->`.
    #[strum(serialize = "cdc-token")]
    Cdc,
    /// `<colon-token>`, `:`.
    #[strum(serialize = "colon-token")]
    Colon,
    /// `<semicolon-token>`, `;`.
    #[strum(serialize = "semicolon-token")]
    Semicolon,
    /// `<comma-token>`, `,`.
    #[strum(serialize = "comma-token")]
    Comma,
    /// `<[-token>`, `[`.
    #[strum(serialize = "[-token")]
    LeftSquare,
    /// `<]-token>`, `]`.
    #[strum(serialize = "]-token")]
    RightSquare,
    /// `<(-token>`, `(`.
    #[strum(serialize = "(-token")]
    LeftParenthesis,
    /// `<)-token>`, `)`.
    #[strum(serialize = ")-token")]
    RightParenthesis,
    /// `<{-token>`, `{`.
    #[strum(serialize = "{-token")]
    LeftCurly,
    /// `<}-token>`, `}`.
    #[strum(serialize = "}-token")]
    RightCurly,
}
