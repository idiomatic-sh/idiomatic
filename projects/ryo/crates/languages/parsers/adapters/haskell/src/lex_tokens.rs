//! Pre-lexed Haskell 2010 + GHC token definitions and offside-layout stack entries.

use crate::constants::{TOK_HAS_ESCAPE, TOK_LINE_START, TOK_NO_SPACE_BEFORE};
use crate::syntax::HaskellFlag;
use crate::tokens::HaskellTokenKind;
use ryo_parser::{SourceOffset, SourceSpan};

/// Lexical token kind emitted by the standalone pure-Rust Haskell 2010 + GHC lexer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HaskellLexKind {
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

impl HaskellLexKind {
    /// Map a lexical token kind directly to its vocabulary [`HaskellTokenKind`].
    #[must_use = "returns the vocabulary HaskellTokenKind for this lexical token"]
    #[inline]
    pub const fn to_token_kind(self) -> HaskellTokenKind {
        match self {
            Self::VarId | Self::ImplicitVar | Self::Label => HaskellTokenKind::VariableLex,
            Self::ConId => HaskellTokenKind::ConstructorLex,
            Self::VarSym => HaskellTokenKind::OperatorLex,
            Self::ConSym => HaskellTokenKind::ConstructorOperatorLex,
            Self::IntLit => HaskellTokenKind::IntegerLex,
            Self::FloatLit => HaskellTokenKind::FloatLex,
            Self::CharLit => HaskellTokenKind::CharLex,
            Self::StringLit => HaskellTokenKind::StringLex,
            Self::Pragma => HaskellTokenKind::PragmaLex,
            Self::Quasiquote => HaskellTokenKind::QuasiquoteBodyLex,
            Self::KwIf => HaskellTokenKind::KwIf,
            Self::KwThen => HaskellTokenKind::KwThen,
            Self::KwElse => HaskellTokenKind::KwElse,
            Self::KwCase => HaskellTokenKind::KwCase,
            Self::KwOf => HaskellTokenKind::KwOf,
            Self::KwDo => HaskellTokenKind::KwDo,
            Self::KwMdo => HaskellTokenKind::KwMdo,
            Self::KwLet => HaskellTokenKind::KwLet,
            Self::KwIn => HaskellTokenKind::KwIn,
            Self::KwWhere => HaskellTokenKind::KwWhere,
            Self::KwCases => HaskellTokenKind::KwCases,
            Self::KwRec => HaskellTokenKind::KwRec,
            Self::KwQualified => HaskellTokenKind::KwQualified,
            Self::KwAs => HaskellTokenKind::KwAs,
            Self::KwHiding => HaskellTokenKind::KwHiding,
            Self::KwFamily => HaskellTokenKind::KwFamily,
            Self::KwVia => HaskellTokenKind::KwVia,
            Self::KwStock => HaskellTokenKind::KwStock,
            Self::KwAnyclass => HaskellTokenKind::KwAnyclass,
            Self::KwForall | Self::KwForallUnicode => HaskellTokenKind::KwForall,
            Self::KwExport => HaskellTokenKind::KwExport,
            Self::KwPattern => HaskellTokenKind::KwPattern,
            Self::KwRole => HaskellTokenKind::KwRole,
            Self::KwNominal => HaskellTokenKind::KwNominal,
            Self::KwRepresentational => HaskellTokenKind::KwRepresentational,
            Self::KwPhantom => HaskellTokenKind::KwPhantom,
            Self::KwGroup => HaskellTokenKind::KwGroup,
            Self::KwBy => HaskellTokenKind::KwBy,
            Self::KwUsing => HaskellTokenKind::KwUsing,
            Self::KwModule => HaskellTokenKind::KwModule,
            Self::KwImport => HaskellTokenKind::KwImport,
            Self::KwData => HaskellTokenKind::KwData,
            Self::KwNewtype => HaskellTokenKind::KwNewtype,
            Self::KwType => HaskellTokenKind::KwType,
            Self::KwClass => HaskellTokenKind::KwClass,
            Self::KwInstance => HaskellTokenKind::KwInstance,
            Self::KwDeriving => HaskellTokenKind::KwDeriving,
            Self::KwDefault => HaskellTokenKind::KwDefault,
            Self::KwInfix => HaskellTokenKind::KwInfix,
            Self::KwInfixl => HaskellTokenKind::KwInfixl,
            Self::KwInfixr => HaskellTokenKind::KwInfixr,
            Self::KwForeign => HaskellTokenKind::KwForeign,
            Self::LParen => HaskellTokenKind::LParen,
            Self::RParen => HaskellTokenKind::RParen,
            Self::LBracket => HaskellTokenKind::LBracket,
            Self::RBracket => HaskellTokenKind::RBracket,
            Self::LBrace => HaskellTokenKind::LBrace,
            Self::RBrace => HaskellTokenKind::RBrace,
            Self::Comma => HaskellTokenKind::Comma,
            Self::Semicolon => HaskellTokenKind::Semicolon,
            Self::Equals => HaskellTokenKind::Equals,
            Self::Arrow => HaskellTokenKind::Arrow,
            Self::LeftArrow => HaskellTokenKind::LeftArrow,
            Self::FatArrow => HaskellTokenKind::FatArrow,
            Self::DoubleColon => HaskellTokenKind::DoubleColon,
            Self::Pipe => HaskellTokenKind::Pipe,
            Self::Backslash => HaskellTokenKind::Backslash,
            Self::At => HaskellTokenKind::At,
            Self::Tilde => HaskellTokenKind::Tilde,
            Self::Bang => HaskellTokenKind::Bang,
            Self::Dot => HaskellTokenKind::Dot,
            Self::DotDot => HaskellTokenKind::DotDot,
            Self::Backtick => HaskellTokenKind::Backtick,
            Self::Underscore => HaskellTokenKind::Underscore,
            Self::Minus => HaskellTokenKind::Minus,
            Self::Dollar => HaskellTokenKind::Dollar,
            Self::Eof
            | Self::ThQuote
            | Self::ThTypedQuote
            | Self::LUnboxed
            | Self::RUnboxed
            | Self::Tick
            | Self::DoubleTick
            | Self::StarUnicode => HaskellTokenKind::PunctLex,
        }
    }
}

/// Compact 16-byte Haskell lexical token stored in the reusable worker token buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HaskellLexToken {
    /// Inclusive UTF-8 start byte offset.
    pub start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    pub end: SourceOffset,
    /// 1-based visual column (with tabs expanded to multiples of 8 per Haskell 2010 §10.3).
    pub col: u32,
    /// Lexical token kind.
    pub kind: HaskellLexKind,
    /// Packed `TOK_*` metadata flags.
    pub flags: u8,
}

impl HaskellLexToken {
    /// Construct a half-open [`SourceSpan`] for this lexical token.
    #[must_use = "returns the token byte span"]
    #[inline]
    pub const fn span(self) -> SourceSpan {
        SourceSpan::new(self.start, self.end)
    }

    /// Inclusive start byte offset as raw `u32`.
    #[must_use = "returns the inclusive start byte offset"]
    #[inline]
    pub fn start_u32(self) -> u32 {
        u32::from(self.start)
    }

    /// Exclusive end byte offset as raw `u32`.
    #[must_use = "returns the exclusive end byte offset"]
    #[inline]
    pub fn end_u32(self) -> u32 {
        u32::from(self.end)
    }

    /// Whether this token is the first non-trivia token on its source line.
    #[must_use = "returns whether this token starts a new source line"]
    #[inline]
    pub const fn is_line_start(self) -> HaskellFlag {
        if (self.flags & TOK_LINE_START) != 0_u8 {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        }
    }

    /// Whether zero whitespace/comments preceded this token after the previous token.
    #[must_use = "returns whether zero trivia preceded this token"]
    #[inline]
    pub const fn no_space_before(self) -> HaskellFlag {
        if (self.flags & TOK_NO_SPACE_BEFORE) != 0_u8 {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        }
    }

    /// Whether this string or character literal contains at least one backslash escape.
    #[must_use = "returns whether this literal contains backslash escapes"]
    #[inline]
    pub const fn has_escape(self) -> HaskellFlag {
        if (self.flags & TOK_HAS_ESCAPE) != 0_u8 {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        }
    }
}

/// Layout block opening style (explicit `{ ; }` vs offside column rule).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsLayoutMode {
    /// Explicit `{ ... }` brace-delimited block.
    Explicit,
    /// Implicit offside-rule block anchored at 1-based visual column `col`.
    Implicit(u32),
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
