//! Lexical token kinds for Elixir, using distinct names from AST productions.

/// A lexical token or trivia slice owned by an Elixir syntax production.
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
    /// Line comment `# ...` trivia.
    Comment,
    /// Lexical token for an `identifier` leaf.
    IdentifierLex,
    /// Lexical token for an `alias` leaf.
    AliasLex,
    /// Lexical token for an `atom` leaf.
    AtomLex,
    /// Lexical token for a `keyword` leaf.
    KeywordLex,
    /// Lexical token for an `integer` leaf.
    IntegerLex,
    /// Lexical token for a `float` leaf.
    FloatLex,
    /// Lexical token for a `char` leaf.
    CharLex,
    /// Lexical token for a `boolean` leaf.
    BooleanLex,
    /// Lexical token for a `nil` leaf.
    NilLex,
    /// Lexical token for an `operator_identifier` leaf.
    OperatorIdentifierLex,
    /// Lexical token for a `quoted_content` leaf.
    QuotedContentLex,
    /// Lexical token for an `escape_sequence` leaf.
    EscapeSequenceLex,
    /// Lexical token for a `sigil_name` leaf.
    SigilNameLex,
    /// Lexical token for a `sigil_modifiers` leaf.
    SigilModifiersLex,
    /// Keyword `do`.
    KwDo,
    /// Keyword `end`.
    KwEnd,
    /// Keyword `fn`.
    KwFn,
    /// Keyword `after`.
    KwAfter,
    /// Keyword `catch`.
    KwCatch,
    /// Keyword `else`.
    KwElse,
    /// Keyword `rescue`.
    KwRescue,
    /// Keyword `true`.
    KwTrue,
    /// Keyword `false`.
    KwFalse,
    /// Keyword `nil`.
    KwNil,
    /// Operator `|>`.
    OpPipe,
    /// Operator `=`.
    OpMatch,
    /// Operator `==`.
    OpEq,
    /// Operator `!=`.
    OpNeq,
    /// Operator `===`.
    OpStrictEq,
    /// Operator `!==`.
    OpStrictNeq,
    /// Operator `=~`.
    OpRegexMatch,
    /// Operator `<`.
    OpLt,
    /// Operator `>`.
    OpGt,
    /// Operator `<=`.
    OpLe,
    /// Operator `>=`.
    OpGe,
    /// Operator `&&`.
    OpAnd,
    /// Operator `||`.
    OpOr,
    /// Operator `&&&`.
    OpBitAnd,
    /// Operator `|||`.
    OpBitOr,
    /// Operator `^^^`.
    OpBitXor,
    /// Operator `~~~`.
    OpBitNot,
    /// Operator `and`.
    OpKwAnd,
    /// Operator `or`.
    OpKwOr,
    /// Operator `not`.
    OpKwNot,
    /// Operator `!`.
    OpBang,
    /// Operator `in`.
    OpIn,
    /// Operator `not in`.
    OpNotIn,
    /// Operator `+`.
    OpPlus,
    /// Operator `-`.
    OpMinus,
    /// Operator `*`.
    OpStar,
    /// Operator `/`.
    OpSlash,
    /// Operator `**`.
    OpPower,
    /// Operator `++`.
    OpPlusPlus,
    /// Operator `--`.
    OpMinusMinus,
    /// Operator `+++`.
    OpPlus3,
    /// Operator `---`.
    OpMinus3,
    /// Operator `<>`.
    OpConcat,
    /// Operator `..`.
    OpRange,
    /// Operator `//`.
    OpStep,
    /// Operator `<-`.
    OpLeftArrow,
    /// Operator `->`.
    OpArrow,
    /// Operator `=>`.
    OpFatArrow,
    /// Operator `\\`.
    OpDefault,
    /// Operator `when`.
    OpWhen,
    /// Operator `::`.
    OpDoubleColon,
    /// Operator `|`.
    OpBar,
    /// Operator `&`.
    OpAmp,
    /// Operator `@`.
    OpAt,
    /// Operator `^`.
    OpCaret,
    /// Operator `.`.
    OpDot,
    /// Operator `<<<`.
    OpArrowL3,
    /// Operator `>>>`.
    OpArrowR3,
    /// Operator `<<~`.
    OpArrowLTilde,
    /// Operator `~>>`.
    OpArrowRTilde,
    /// Operator `<~`.
    OpLtTilde,
    /// Operator `~>`.
    OpTildeGt,
    /// Operator `<~>`.
    OpLtTildeGt,
    /// Operator `<|>`.
    OpChoice,
    /// Left parenthesis `(`.
    LParen,
    /// Right parenthesis `)`.
    RParen,
    /// Left bracket `[`.
    LBracket,
    /// Right bracket `]`.
    RBracket,
    /// Left brace `{`.
    LBrace,
    /// Right brace `}`.
    RBrace,
    /// Bitstring open `<<`.
    LBitstring,
    /// Bitstring close `>>`.
    RBitstring,
    /// Interpolation open `#{`.
    InterpStart,
    /// Map prefix `%`.
    Percent,
    /// Sigil prefix `~`.
    Tilde,
    /// Comma `,`.
    Comma,
    /// Semicolon `;`.
    Semicolon,
    /// Colon `:`.
    Colon,
    /// Double-quote delimiter `"` or `"""`.
    DoubleQuote,
    /// Single-quote delimiter `'` or `'''`.
    SingleQuote,
    /// Other unnamed punctuation or delimiter token.
    PunctLex,
    /// Lexer or parser error sentinel token.
    ErrorLex,
}
