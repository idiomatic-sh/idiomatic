//! Closed Go lexical token vocabulary (operators, delimiters, keywords, and comments).

/// Lexical tokens of Go exposed alongside AST productions.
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
    /// Line or block comment (`//...` or `/*...*/`).
    Comment,
    /// `+`.
    Add,
    /// `-`.
    Sub,
    /// `*`.
    Mul,
    /// `/`.
    Quo,
    /// `%`.
    Rem,
    /// `&`.
    And,
    /// `|`.
    Or,
    /// `^`.
    Xor,
    /// `<<`.
    Shl,
    /// `>>`.
    Shr,
    /// `&^`.
    AndNot,
    /// `+=`.
    AddAssign,
    /// `-=`.
    SubAssign,
    /// `*=`.
    MulAssign,
    /// `/=`.
    QuoAssign,
    /// `%=`.
    RemAssign,
    /// `&=`.
    AndAssign,
    /// `|=`.
    OrAssign,
    /// `^=`.
    XorAssign,
    /// `<<=`.
    ShlAssign,
    /// `>>=`.
    ShrAssign,
    /// `&^=`.
    AndNotAssign,
    /// `&&`.
    Land,
    /// `||`.
    Lor,
    /// `<-`.
    Arrow,
    /// `++`.
    Inc,
    /// `--`.
    Dec,
    /// `==`.
    Eql,
    /// `<`.
    Lss,
    /// `>`.
    Gtr,
    /// `=`.
    Assign,
    /// `!`.
    Not,
    /// `!=`.
    Neq,
    /// `<=`.
    Leq,
    /// `>=`.
    Geq,
    /// `:=`.
    Define,
    /// `...`.
    Ellipsis,
    /// `(`.
    Lparen,
    /// `[`.
    Lbrack,
    /// `{`.
    Lbrace,
    /// `,`.
    Comma,
    /// `.`.
    Period,
    /// `)`.
    Rparen,
    /// `]`.
    Rbrack,
    /// `}`.
    Rbrace,
    /// `;`.
    Semicolon,
    /// `:`.
    Colon,
    /// `~`.
    Tilde,
    /// `"`.
    DoubleQuote,
    /// `` ` ``.
    Backtick,
    /// `break`.
    Break,
    /// `case`.
    Case,
    /// `chan`.
    Chan,
    /// `const`.
    Const,
    /// `continue`.
    Continue,
    /// `default`.
    Default,
    /// `defer`.
    Defer,
    /// `else`.
    Else,
    /// `fallthrough`.
    Fallthrough,
    /// `for`.
    For,
    /// `func`.
    Func,
    /// `go`.
    Go,
    /// `goto`.
    Goto,
    /// `if`.
    If,
    /// `import`.
    Import,
    /// `interface`.
    Interface,
    /// `map`.
    Map,
    /// `package`.
    Package,
    /// `range`.
    Range,
    /// `return`.
    Return,
    /// `select`.
    Select,
    /// `struct`.
    Struct,
    /// `switch`.
    Switch,
    /// `type`.
    Type,
    /// `var`.
    Var,
}
