//! Lexical token kinds for Haskell, using distinct names from AST productions.

/// A lexical token or trivia slice owned by a Haskell syntax production.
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
    /// Line (`-- ...`) or block (`{- ... -}`) comment trivia.
    Comment,
    /// Haddock documentation comment trivia.
    Haddock,
    /// C preprocessor directive line trivia.
    Cpp,
    /// Pragma lexical body token (`{-# ... #-}`).
    PragmaLex,
    /// Identifier lexical token for a variable leaf.
    VariableLex,
    /// Identifier lexical token for a constructor leaf.
    ConstructorLex,
    /// Operator symbol lexical token.
    OperatorLex,
    /// Constructor operator symbol lexical token.
    ConstructorOperatorLex,
    /// Integer literal lexical token.
    IntegerLex,
    /// Floating-point literal lexical token.
    FloatLex,
    /// Character literal lexical token.
    CharLex,
    /// String literal lexical token.
    StringLex,
    /// Module identifier lexical token.
    ModuleIdLex,
    /// Quasiquote body lexical token.
    QuasiquoteBodyLex,
    /// Keyword `if`.
    KwIf,
    /// Keyword `then`.
    KwThen,
    /// Keyword `else`.
    KwElse,
    /// Keyword `case`.
    KwCase,
    /// Keyword `cases`.
    KwCases,
    /// Keyword `of`.
    KwOf,
    /// Keyword `do`.
    KwDo,
    /// Keyword `mdo`.
    KwMdo,
    /// Keyword `rec`.
    KwRec,
    /// Keyword `let`.
    KwLet,
    /// Keyword `in`.
    KwIn,
    /// Keyword `where`.
    KwWhere,
    /// Keyword `module`.
    KwModule,
    /// Keyword `import`.
    KwImport,
    /// Keyword `qualified`.
    KwQualified,
    /// Keyword `as`.
    KwAs,
    /// Keyword `hiding`.
    KwHiding,
    /// Keyword `data`.
    KwData,
    /// Keyword `newtype`.
    KwNewtype,
    /// Keyword `type`.
    KwType,
    /// Keyword `family`.
    KwFamily,
    /// Keyword `class`.
    KwClass,
    /// Keyword `instance`.
    KwInstance,
    /// Keyword `deriving`.
    KwDeriving,
    /// Keyword `via`.
    KwVia,
    /// Keyword `stock`.
    KwStock,
    /// Keyword `anyclass`.
    KwAnyclass,
    /// Keyword `default`.
    KwDefault,
    /// Keyword `infix`.
    KwInfix,
    /// Keyword `infixl`.
    KwInfixl,
    /// Keyword `infixr`.
    KwInfixr,
    /// Keyword `forall` or `∀`.
    KwForall,
    /// Keyword `foreign`.
    KwForeign,
    /// Keyword `export`.
    KwExport,
    /// Keyword `pattern`.
    KwPattern,
    /// Keyword `role`.
    KwRole,
    /// Keyword `nominal`.
    KwNominal,
    /// Keyword `representational`.
    KwRepresentational,
    /// Keyword `phantom`.
    KwPhantom,
    /// Keyword `group`.
    KwGroup,
    /// Keyword `by`.
    KwBy,
    /// Keyword `using`.
    KwUsing,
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
    /// Comma `,`.
    Comma,
    /// Semicolon `;`.
    Semicolon,
    /// Equals sign `=`.
    Equals,
    /// Right arrow `->` or `→`.
    Arrow,
    /// Left arrow `<-` or `←`.
    LeftArrow,
    /// Fat arrow `=>` or `⇒`.
    FatArrow,
    /// Double colon `::` or `∷`.
    DoubleColon,
    /// Pipe `|`.
    Pipe,
    /// Backslash `\`.
    Backslash,
    /// At-sign `@`.
    At,
    /// Tilde `~`.
    Tilde,
    /// Bang `!`.
    Bang,
    /// Dot `.`.
    Dot,
    /// Double dot `..`.
    DotDot,
    /// Backtick `` ` ``.
    Backtick,
    /// Underscore `_`.
    Underscore,
    /// Minus `-`.
    Minus,
    /// Dollar `$` or `$$`.
    Dollar,
    /// Other unnamed punctuation or Template Haskell delimiter token.
    PunctLex,
    /// Lexer or parser error sentinel token.
    ErrorLex,
}
