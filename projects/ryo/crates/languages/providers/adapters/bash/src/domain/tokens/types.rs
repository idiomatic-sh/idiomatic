//! Lexical token kinds for Bash, using distinct names from AST productions.

/// A lexical token or trivia slice owned by a Bash syntax production.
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
    /// Line comment or shebang (`# ...`).
    Comment,
    /// Lexical slice of a `word` leaf.
    WordLex,
    /// Lexical slice of a single-quoted `raw_string` leaf.
    RawStringLex,
    /// Lexical slice of an ANSI-C `ansi_c_string` leaf.
    AnsiCStringLex,
    /// Lexical slice of a `string_content` leaf.
    StringContentLex,
    /// Lexical slice of a `variable_name` leaf.
    VariableNameLex,
    /// Lexical slice of a `special_variable_name` leaf.
    SpecialVariableNameLex,
    /// Lexical slice of a `test_operator` leaf.
    TestOperatorLex,
    /// Lexical slice of a `regex` leaf.
    RegexLex,
    /// Lexical slice of an `extglob_pattern` leaf.
    ExtglobPatternLex,
    /// Lexical slice of a `file_descriptor` leaf.
    FileDescriptorLex,
    /// Lexical slice of a `heredoc_start` leaf.
    HeredocStartLex,
    /// Lexical slice of a `heredoc_content` leaf.
    HeredocContentLex,
    /// Lexical slice of a `heredoc_end` leaf.
    HeredocEndLex,
    /// Lexical slice of a plain `number` literal.
    NumberLex,
    /// Keyword `if`.
    KwIf,
    /// Keyword `then`.
    KwThen,
    /// Keyword `elif`.
    KwElif,
    /// Keyword `else`.
    KwElse,
    /// Keyword `fi`.
    KwFi,
    /// Keyword `for`.
    KwFor,
    /// Keyword `in`.
    KwIn,
    /// Keyword `do`.
    KwDo,
    /// Keyword `done`.
    KwDone,
    /// Keyword `while`.
    KwWhile,
    /// Keyword `until`.
    KwUntil,
    /// Keyword `case`.
    KwCase,
    /// Keyword `esac`.
    KwEsac,
    /// Keyword `function`.
    KwFunction,
    /// Keyword `select`.
    KwSelect,
    /// Keyword `declare`.
    KwDeclare,
    /// Keyword `typeset`.
    KwTypeset,
    /// Keyword `export`.
    KwExport,
    /// Keyword `readonly`.
    KwReadonly,
    /// Keyword `local`.
    KwLocal,
    /// Keyword `unset`.
    KwUnset,
    /// Keyword `unsetenv`.
    KwUnsetenv,
    /// Left parenthesis `(`.
    LParen,
    /// Right parenthesis `)`.
    RParen,
    /// Arithmetic opening `((`.
    DoubleLParen,
    /// Arithmetic closing `))`.
    DoubleRParen,
    /// Left bracket `[`.
    LBracket,
    /// Right bracket `]`.
    RBracket,
    /// Extended test opening `[[`.
    DoubleLBracket,
    /// Extended test closing `]]`.
    DoubleRBracket,
    /// Left brace `{`.
    LBrace,
    /// Right brace `}`.
    RBrace,
    /// Dollar sigil `$`.
    Dollar,
    /// Command substitution opening `$(`.
    DollarLParen,
    /// Arithmetic expansion opening `$((`.
    DollarDoubleLParen,
    /// Legacy arithmetic expansion opening `$[`.
    DollarLBracket,
    /// Parameter expansion opening `${`.
    DollarLBrace,
    /// Dollar-backtick opening `` $` ``.
    DollarBacktick,
    /// Backtick delimiter `` ` ``.
    Backtick,
    /// Empty backtick substitution (two adjacent backticks).
    EmptyBacktick,
    /// Double quote `"`.
    DoubleQuote,
    /// Pipe `|`.
    Pipe,
    /// Pipe stdout and stderr `|&`.
    PipeAmp,
    /// Logical AND `&&`.
    AndAnd,
    /// Logical OR `||`.
    OrOr,
    /// Background or bitwise AND `&`.
    Amp,
    /// Command separator `;`.
    Semi,
    /// Case terminator `;;`.
    DoubleSemi,
    /// Case fallthrough `;&`.
    SemiAmp,
    /// Case continue-testing `;;&`.
    DoubleSemiAmp,
    /// Negation `!`.
    Bang,
    /// Assignment or equality `=`.
    Eq,
    /// Equality `==`.
    EqEq,
    /// Inequality `!=`.
    NotEq,
    /// Regex match `=~`.
    EqTilde,
    /// Less-than or input redirection `<`.
    Lt,
    /// Less-or-equal `<=`.
    Le,
    /// Greater-than or output redirection `>`.
    Gt,
    /// Greater-or-equal `>=`.
    Ge,
    /// Plus `+`.
    Plus,
    /// Minus `-`.
    Minus,
    /// Star `*`.
    Star,
    /// Slash `/`.
    Slash,
    /// Percent `%`.
    Percent,
    /// Caret `^`.
    Caret,
    /// Tilde `~`.
    Tilde,
    /// Question mark `?`.
    Question,
    /// Colon `:`.
    Colon,
    /// Comma `,`.
    Comma,
    /// At-sign `@`.
    At,
    /// Hash `#`.
    Hash,
    /// Double hash `##`.
    DoubleHash,
    /// Double percent `%%`.
    DoublePercent,
    /// Double slash `//`.
    DoubleSlash,
    /// Exponentiation `**`.
    DoubleStar,
    /// Increment `++`.
    DoublePlus,
    /// Decrement `--`.
    DoubleMinus,
    /// Add-assign `+=`.
    PlusEq,
    /// Sub-assign `-=`.
    MinusEq,
    /// Mul-assign `*=`.
    StarEq,
    /// Div-assign `/=`.
    SlashEq,
    /// Mod-assign `%=`.
    PercentEq,
    /// Xor-assign `^=`.
    CaretEq,
    /// Bit-and-assign `&=`.
    AmpEq,
    /// Bit-or-assign `|=`.
    PipeEq,
    /// Pow-assign `**=`.
    DoubleStarEq,
    /// Left shift or heredoc `<<`.
    Shl,
    /// Right shift or append redirect `>>`.
    Shr,
    /// Left-shift-assign `<<=`.
    ShlEq,
    /// Right-shift-assign `>>=`.
    ShrEq,
    /// Clobber output redirect `>|`.
    RedirectClobber,
    /// Input fd duplication `<&`.
    RedirectInDup,
    /// Output fd duplication `>&`.
    RedirectOutDup,
    /// Close input fd `<&-`.
    RedirectInClose,
    /// Close output fd `>&-`.
    RedirectOutClose,
    /// Redirect stdout and stderr `&>`.
    RedirectBoth,
    /// Append stdout and stderr `&>>`.
    RedirectBothAppend,
    /// Tab-stripping heredoc `<<-`.
    HeredocStripOp,
    /// Herestring `<<<`.
    HerestringOp,
    /// Input process substitution `<(`.
    ProcSubIn,
    /// Output process substitution `>(`.
    ProcSubOut,
    /// Parameter expansion compound operator (`:-`, `:=`, `:?`, `:+`, `/#`, `/%`, `^^`, `,,`).
    ExpOp,
    /// Test logical AND `-a`.
    TestAnd,
    /// Test logical OR `-o`.
    TestOr,
    /// Brace range `..`.
    DotDot,
    /// Other unnamed punctuation or expansion operator token.
    PunctLex,
    /// Lexer or parser error sentinel token.
    ErrorLex,
}
