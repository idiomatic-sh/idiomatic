//! Closed SQL lexical token kinds in kebab-case.

/// Lexical token emitted by ISO/IEC 9075 SQL tokenization.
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
    /// Unquoted SQL keyword (`SELECT`, `FROM`, `AS`, `DISTINCT`, `JOIN`, etc.).
    Keyword,
    /// Unquoted non-keyword SQL identifier.
    Ident,
    /// Delimited/quoted SQL identifier (`"col"`, `` `col` ``, `[col]`).
    QuotedIdent,
    /// Numeric literal token.
    Number,
    /// Single-quoted string literal (`'...'`).
    SingleQuotedString,
    /// Double-quoted string literal (`"..."`).
    DoubleQuotedString,
    /// Dollar-quoted string literal (`$$...$$`).
    DollarQuotedString,
    /// Equality operator `=`.
    Eq,
    /// Inequality operator `!=` or `<>`.
    Neq,
    /// Less-than operator `<`.
    Lt,
    /// Greater-than operator `>`.
    Gt,
    /// Less-than-or-equal operator `<=`.
    LtEq,
    /// Greater-than-or-equal operator `>=`.
    GtEq,
    /// Addition or unary plus operator `+`.
    Plus,
    /// Subtraction or unary minus operator `-`.
    Minus,
    /// Multiplication or wildcard operator `*`.
    Mul,
    /// Division operator `/`.
    Div,
    /// Modulo operator `%`.
    Mod,
    /// Double-colon cast operator `::`.
    DoubleColon,
    /// String concatenation operator `||`.
    StringConcat,
    /// Opening parenthesis `(`.
    LParen,
    /// Closing parenthesis `)`.
    RParen,
    /// Opening bracket `[`.
    LBracket,
    /// Closing bracket `]`.
    RBracket,
    /// Comma separator `,`.
    Comma,
    /// Statement terminator `;`.
    SemiColon,
    /// Qualification dot `.`.
    Period,
    /// Colon separator `:`.
    Colon,
    /// Bind parameter placeholder (`?`, `$1`, `:name`).
    Placeholder,
    /// Other SQL punctuation or dialect-specific operator token.
    Other,
}
