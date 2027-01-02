//! Pre-lexed Haskell 2010 + GHC token definitions and offside-layout stack entries.

use crate::constants::{TOK_HAS_ESCAPE, TOK_LINE_START, TOK_NO_SPACE_BEFORE};
use crate::schema::{LexFlags, VisualCol};
use crate::syntax::LexFlag;
use crate::tokens::Token;
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::SourceSpan;

/// Lexical token kind emitted by the standalone pure-Rust Haskell 2010 + GHC lexer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LexKind {
    /// End of file sentinel.
    Eof,
    /// Lowercase identifier (`foo`, `x'`, `foo#`, contextual keywords like `as`/`hiding`/`forall`).
    VarId,
    /// Uppercase identifier (`Just`, `Data`, `Int#`).
    ConId,
    /// Symbolic variable operator (`+`, `$`, `.`, `>>=`, `<$>`, etc.).
    VarSym,
    /// Symbolic constructor operator starting with `:` (`:`, `:+:`, `:.:`).
    ConSym,
    /// Integer literal (`42`, `0xFF`, `0o77`, `0b101`, `1_000`, `1#`).
    IntLit,
    /// Floating-point literal (`3.14`, `1e-5`, `0x1.fp+2`, `1.0#`).
    FloatLit,
    /// Character literal (`'a'`, `'\n'`, `'\x1f'`).
    CharLit,
    /// String literal (`"hello"`, with escapes and string gaps).
    StringLit,
    /// GHC pragma (`{-# ... #-}`).
    Pragma,
    /// Quasiquote (`[quoter|...|]`) scanned as a single balanced lexical unit.
    Quasiquote,
    /// Template Haskell quote (`[|...|]`, `[e|...|]`, `[p|...|]`, `[t|...|]`, `[d|...|]`).
    ThQuote,
    /// Typed Template Haskell quote (`[||...||]`).
    ThTypedQuote,
    /// Implicit parameter variable (`?foo`).
    ImplicitVar,
    /// Overloaded label (`#foo`).
    Label,
    /// Reserved keyword `case`.
    KwCase,
    /// Reserved keyword `class`.
    KwClass,
    /// Reserved keyword `data`.
    KwData,
    /// Reserved keyword `default`.
    KwDefault,
    /// Reserved keyword `deriving`.
    KwDeriving,
    /// Reserved keyword `do`.
    KwDo,
    /// Reserved keyword `else`.
    KwElse,
    /// Reserved keyword `foreign`.
    KwForeign,
    /// Reserved keyword `if`.
    KwIf,
    /// Reserved keyword `import`.
    KwImport,
    /// Reserved keyword `in`.
    KwIn,
    /// Reserved keyword `infix`.
    KwInfix,
    /// Reserved keyword `infixl`.
    KwInfixl,
    /// Reserved keyword `infixr`.
    KwInfixr,
    /// Reserved keyword `instance`.
    KwInstance,
    /// Reserved keyword `let`.
    KwLet,
    /// Reserved keyword `mdo`.
    KwMdo,
    /// Reserved keyword `module`.
    KwModule,
    /// Reserved keyword `newtype`.
    KwNewtype,
    /// Reserved keyword `of`.
    KwOf,
    /// Reserved keyword `then`.
    KwThen,
    /// Reserved keyword `type`.
    KwType,
    /// Reserved keyword `where`.
    KwWhere,
    /// Contextual keyword `cases` (promoted by parser in `\cases`).
    KwCases,
    /// Contextual keyword `rec` (promoted by parser in `do`/`mdo` `rec` blocks).
    KwRec,
    /// Contextual keyword `qualified` (promoted by parser in `import` declarations).
    KwQualified,
    /// Contextual keyword `as` (promoted by parser in `import` aliases).
    KwAs,
    /// Contextual keyword `hiding` (promoted by parser in `import` hiding clauses).
    KwHiding,
    /// Contextual keyword `family` (promoted by parser in `data family`/`type family`).
    KwFamily,
    /// Contextual keyword `via` (promoted by parser in `deriving ... via`).
    KwVia,
    /// Contextual keyword `stock` (promoted by parser in `deriving stock`).
    KwStock,
    /// Contextual keyword `anyclass` (promoted by parser in `deriving anyclass`).
    KwAnyclass,
    /// Contextual keyword `forall` (promoted by parser in quantified types/constructors).
    KwForall,
    /// Contextual keyword `export` (promoted by parser in `foreign export`).
    KwExport,
    /// Contextual keyword `pattern` (promoted by parser in `pattern` synonyms/namespaces).
    KwPattern,
    /// Contextual keyword `role` (promoted by parser in `type role`).
    KwRole,
    /// Contextual keyword `nominal` (promoted by parser in `type role`).
    KwNominal,
    /// Contextual keyword `representational` (promoted by parser in `type role`).
    KwRepresentational,
    /// Contextual keyword `phantom` (promoted by parser in `type role`).
    KwPhantom,
    /// Contextual keyword `group` (promoted by parser in transform comprehensions).
    KwGroup,
    /// Contextual keyword `by` (promoted by parser in transform comprehensions).
    KwBy,
    /// Contextual keyword `using` (promoted by parser in transform comprehensions).
    KwUsing,
    /// Unicode universal quantifier `∀`.
    KwForallUnicode,
    /// Wildcard `_`.
    Underscore,
    /// `(`.
    LParen,
    /// `)`.
    RParen,
    /// `[`.
    LBracket,
    /// `]`.
    RBracket,
    /// `{`.
    LBrace,
    /// `}`.
    RBrace,
    /// Unboxed tuple/sum opener `(#`.
    LUnboxed,
    /// Unboxed tuple/sum closer `#)`.
    RUnboxed,
    /// `,`.
    Comma,
    /// `;`.
    Semicolon,
    /// `=`.
    Equals,
    /// `->` or `→`.
    Arrow,
    /// `<-` or `←`.
    LeftArrow,
    /// `=>` or `⇒`.
    FatArrow,
    /// `::` or `∷`.
    DoubleColon,
    /// `|`.
    Pipe,
    /// `\`.
    Backslash,
    /// `@`.
    At,
    /// `~`.
    Tilde,
    /// `!`.
    Bang,
    /// `.`.
    Dot,
    /// `..`.
    DotDot,
    /// `` ` ``.
    Backtick,
    /// `-`.
    Minus,
    /// `'` (`DataKinds` promotion or TH name quote).
    Tick,
    /// `''` (TH type quote).
    DoubleTick,
    /// `$` or `$$`.
    Dollar,
    /// Type-level star `★`.
    StarUnicode,
}

impl LexKind {
    /// Map a lexical token kind directly to its vocabulary [`Token`].
    #[must_use = "returns the vocabulary Token for this lexical token"]
    #[inline]
    pub const fn to_token_kind(self) -> Token {
        match self {
            Self::VarId | Self::ImplicitVar | Self::Label => Token::VariableLex,
            Self::ConId => Token::ConstructorLex,
            Self::VarSym => Token::OperatorLex,
            Self::ConSym => Token::ConstructorOperatorLex,
            Self::IntLit => Token::IntegerLex,
            Self::FloatLit => Token::FloatLex,
            Self::CharLit => Token::CharLex,
            Self::StringLit => Token::StringLex,
            Self::Pragma => Token::PragmaLex,
            Self::Quasiquote => Token::QuasiquoteBodyLex,
            Self::KwIf => Token::KwIf,
            Self::KwThen => Token::KwThen,
            Self::KwElse => Token::KwElse,
            Self::KwCase => Token::KwCase,
            Self::KwOf => Token::KwOf,
            Self::KwDo => Token::KwDo,
            Self::KwMdo => Token::KwMdo,
            Self::KwLet => Token::KwLet,
            Self::KwIn => Token::KwIn,
            Self::KwWhere => Token::KwWhere,
            Self::KwCases => Token::KwCases,
            Self::KwRec => Token::KwRec,
            Self::KwQualified => Token::KwQualified,
            Self::KwAs => Token::KwAs,
            Self::KwHiding => Token::KwHiding,
            Self::KwFamily => Token::KwFamily,
            Self::KwVia => Token::KwVia,
            Self::KwStock => Token::KwStock,
            Self::KwAnyclass => Token::KwAnyclass,
            Self::KwForall | Self::KwForallUnicode => Token::KwForall,
            Self::KwExport => Token::KwExport,
            Self::KwPattern => Token::KwPattern,
            Self::KwRole => Token::KwRole,
            Self::KwNominal => Token::KwNominal,
            Self::KwRepresentational => Token::KwRepresentational,
            Self::KwPhantom => Token::KwPhantom,
            Self::KwGroup => Token::KwGroup,
            Self::KwBy => Token::KwBy,
            Self::KwUsing => Token::KwUsing,
            Self::KwModule => Token::KwModule,
            Self::KwImport => Token::KwImport,
            Self::KwData => Token::KwData,
            Self::KwNewtype => Token::KwNewtype,
            Self::KwType => Token::KwType,
            Self::KwClass => Token::KwClass,
            Self::KwInstance => Token::KwInstance,
            Self::KwDeriving => Token::KwDeriving,
            Self::KwDefault => Token::KwDefault,
            Self::KwInfix => Token::KwInfix,
            Self::KwInfixl => Token::KwInfixl,
            Self::KwInfixr => Token::KwInfixr,
            Self::KwForeign => Token::KwForeign,
            Self::LParen => Token::LParen,
            Self::RParen => Token::RParen,
            Self::LBracket => Token::LBracket,
            Self::RBracket => Token::RBracket,
            Self::LBrace => Token::LBrace,
            Self::RBrace => Token::RBrace,
            Self::Comma => Token::Comma,
            Self::Semicolon => Token::Semicolon,
            Self::Equals => Token::Equals,
            Self::Arrow => Token::Arrow,
            Self::LeftArrow => Token::LeftArrow,
            Self::FatArrow => Token::FatArrow,
            Self::DoubleColon => Token::DoubleColon,
            Self::Pipe => Token::Pipe,
            Self::Backslash => Token::Backslash,
            Self::At => Token::At,
            Self::Tilde => Token::Tilde,
            Self::Bang => Token::Bang,
            Self::Dot => Token::Dot,
            Self::DotDot => Token::DotDot,
            Self::Backtick => Token::Backtick,
            Self::Underscore => Token::Underscore,
            Self::Minus => Token::Minus,
            Self::Dollar => Token::Dollar,
            Self::Eof
            | Self::ThQuote
            | Self::ThTypedQuote
            | Self::LUnboxed
            | Self::RUnboxed
            | Self::Tick
            | Self::DoubleTick
            | Self::StarUnicode => Token::PunctLex,
        }
    }
}

/// Compact 16-byte Haskell lexical token stored in the reusable worker token buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LexToken {
    /// Inclusive UTF-8 start byte offset.
    pub start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    pub end: SourceOffset,
    /// 1-based visual column (with tabs expanded to multiples of 8 per Haskell 2010 §10.3).
    pub col: VisualCol,
    /// Lexical token kind.
    pub kind: LexKind,
    /// Packed `TOK_*` metadata flags.
    pub flags: LexFlags,
}

impl LexToken {
    /// Construct a half-open [`SourceSpan`] for this lexical token.
    #[must_use = "returns the token byte span"]
    #[inline]
    pub const fn span(self) -> SourceSpan {
        SourceSpan { start: self.start, end: self.end }
    }

    /// Whether this token is the first non-trivia token on its source line.
    #[must_use = "returns whether this token starts a new source line"]
    #[inline]
    pub const fn is_line_start(self) -> LexFlag {
        self.flags.has_any(LexFlags(TOK_LINE_START))
    }

    /// Whether zero whitespace/comments preceded this token after the previous token.
    #[must_use = "returns whether zero trivia preceded this token"]
    #[inline]
    pub const fn no_space_before(self) -> LexFlag {
        self.flags.has_any(LexFlags(TOK_NO_SPACE_BEFORE))
    }

    /// Whether this string or character literal contains at least one backslash escape.
    #[must_use = "returns whether this literal contains backslash escapes"]
    #[inline]
    pub const fn has_escape(self) -> LexFlag {
        self.flags.has_any(LexFlags(TOK_HAS_ESCAPE))
    }
}

/// Layout block opening style (explicit `{ ; }` vs offside column rule).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsLayoutMode {
    /// Explicit `{ ... }` brace-delimited block.
    Explicit,
    /// Implicit offside-rule block anchored at 1-based visual column `col`.
    Implicit(VisualCol),
}

/// Purpose of an active layout block on the parser's layout stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsLayoutKind {
    /// Top-level module declarations.
    Module,
    /// `where` local bindings.
    Where,
    /// `let` local bindings (`let ... in ...` or `do`/`guard` `let`).
    Let,
    /// `do` / `mdo` / `rec` statement block.
    Do,
    /// `case ... of` / `\case` / `\cases` alternatives block.
    Case,
    /// `class ... where` / `instance ... where` / `data ... where` block.
    DeclBlock,
}

/// One active layout context entry on the explicit parser layout stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HsLayoutEntry {
    /// Explicit braces or implicit offside column.
    pub(crate) mode: HsLayoutMode,
    /// Construct owning this layout block.
    pub(crate) kind: HsLayoutKind,
}
