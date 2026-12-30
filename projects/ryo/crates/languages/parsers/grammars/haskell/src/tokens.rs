//! Compact 1-byte Haskell lexical token vocabulary and 128-bit token presence bitmask.

use crate::schema::{HaskellTokenBitIndex, HaskellTokenMaskBits};
use crate::syntax::HaskellFlag;

/// Compact 1-byte Haskell lexical token and trivia vocabulary (`82` variants).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum HaskellTokenKind {
    /// Line (`-- ...`) or block (`{- ... -}`) comment trivia.
    Comment = 0,
    /// Haddock documentation comment trivia.
    Haddock = 1,
    /// C preprocessor directive line trivia.
    Cpp = 2,
    /// Pragma lexical body token (`{-# ... #-}`).
    PragmaLex = 3,
    /// Identifier lexical token for a variable leaf.
    VariableLex = 4,
    /// Identifier lexical token for a constructor leaf.
    ConstructorLex = 5,
    /// Operator symbol lexical token.
    OperatorLex = 6,
    /// Constructor operator symbol lexical token.
    ConstructorOperatorLex = 7,
    /// Integer literal lexical token.
    IntegerLex = 8,
    /// Floating-point literal lexical token.
    FloatLex = 9,
    /// Character literal lexical token.
    CharLex = 10,
    /// String literal lexical token.
    StringLex = 11,
    /// Module identifier lexical token.
    ModuleIdLex = 12,
    /// Quasiquote body lexical token.
    QuasiquoteBodyLex = 13,
    /// Keyword `if`.
    KwIf = 14,
    /// Keyword `then`.
    KwThen = 15,
    /// Keyword `else`.
    KwElse = 16,
    /// Keyword `case`.
    KwCase = 17,
    /// Keyword `cases`.
    KwCases = 18,
    /// Keyword `of`.
    KwOf = 19,
    /// Keyword `do`.
    KwDo = 20,
    /// Keyword `mdo`.
    KwMdo = 21,
    /// Keyword `rec`.
    KwRec = 22,
    /// Keyword `let`.
    KwLet = 23,
    /// Keyword `in`.
    KwIn = 24,
    /// Keyword `where`.
    KwWhere = 25,
    /// Keyword `module`.
    KwModule = 26,
    /// Keyword `import`.
    KwImport = 27,
    /// Keyword `qualified`.
    KwQualified = 28,
    /// Keyword `as`.
    KwAs = 29,
    /// Keyword `hiding`.
    KwHiding = 30,
    /// Keyword `data`.
    KwData = 31,
    /// Keyword `newtype`.
    KwNewtype = 32,
    /// Keyword `type`.
    KwType = 33,
    /// Keyword `family`.
    KwFamily = 34,
    /// Keyword `class`.
    KwClass = 35,
    /// Keyword `instance`.
    KwInstance = 36,
    /// Keyword `deriving`.
    KwDeriving = 37,
    /// Keyword `via`.
    KwVia = 38,
    /// Keyword `stock`.
    KwStock = 39,
    /// Keyword `anyclass`.
    KwAnyclass = 40,
    /// Keyword `default`.
    KwDefault = 41,
    /// Keyword `infix`.
    KwInfix = 42,
    /// Keyword `infixl`.
    KwInfixl = 43,
    /// Keyword `infixr`.
    KwInfixr = 44,
    /// Keyword `forall` or `∀`.
    KwForall = 45,
    /// Keyword `foreign`.
    KwForeign = 46,
    /// Keyword `export`.
    KwExport = 47,
    /// Keyword `pattern`.
    KwPattern = 48,
    /// Keyword `role`.
    KwRole = 49,
    /// Keyword `nominal`.
    KwNominal = 50,
    /// Keyword `representational`.
    KwRepresentational = 51,
    /// Keyword `phantom`.
    KwPhantom = 52,
    /// Keyword `group`.
    KwGroup = 53,
    /// Keyword `by`.
    KwBy = 54,
    /// Keyword `using`.
    KwUsing = 55,
    /// Left parenthesis `(`.
    LParen = 56,
    /// Right parenthesis `)`.
    RParen = 57,
    /// Left bracket `[`.
    LBracket = 58,
    /// Right bracket `]`.
    RBracket = 59,
    /// Left brace `{`.
    LBrace = 60,
    /// Right brace `}`.
    RBrace = 61,
    /// Comma `,`.
    Comma = 62,
    /// Semicolon `;`.
    Semicolon = 63,
    /// Equals sign `=`.
    Equals = 64,
    /// Right arrow `->` or `→`.
    Arrow = 65,
    /// Left arrow `<-` or `←`.
    LeftArrow = 66,
    /// Fat arrow `=>` or `⇒`.
    FatArrow = 67,
    /// Double colon `::` or `∷`.
    DoubleColon = 68,
    /// Pipe `|`.
    Pipe = 69,
    /// Backslash `\`.
    Backslash = 70,
    /// At-sign `@`.
    At = 71,
    /// Tilde `~`.
    Tilde = 72,
    /// Bang `!`.
    Bang = 73,
    /// Dot `.`.
    Dot = 74,
    /// Double dot `..`.
    DotDot = 75,
    /// Backtick `` ` ``.
    Backtick = 76,
    /// Underscore `_`.
    Underscore = 77,
    /// Minus `-`.
    Minus = 78,
    /// Dollar `$` or `$$`.
    Dollar = 79,
    /// Other unnamed punctuation or Template Haskell delimiter token.
    PunctLex = 80,
    /// Lexer or parser error sentinel token.
    ErrorLex = 81,
}

impl HaskellTokenKind {
    /// Total number of Haskell lexical token kinds.
    pub const COUNT: usize = 82_usize;

    /// Ordered table of all [`HaskellTokenKind`] variants indexed by discriminant.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Comment,
        Self::Haddock,
        Self::Cpp,
        Self::PragmaLex,
        Self::VariableLex,
        Self::ConstructorLex,
        Self::OperatorLex,
        Self::ConstructorOperatorLex,
        Self::IntegerLex,
        Self::FloatLex,
        Self::CharLex,
        Self::StringLex,
        Self::ModuleIdLex,
        Self::QuasiquoteBodyLex,
        Self::KwIf,
        Self::KwThen,
        Self::KwElse,
        Self::KwCase,
        Self::KwCases,
        Self::KwOf,
        Self::KwDo,
        Self::KwMdo,
        Self::KwRec,
        Self::KwLet,
        Self::KwIn,
        Self::KwWhere,
        Self::KwModule,
        Self::KwImport,
        Self::KwQualified,
        Self::KwAs,
        Self::KwHiding,
        Self::KwData,
        Self::KwNewtype,
        Self::KwType,
        Self::KwFamily,
        Self::KwClass,
        Self::KwInstance,
        Self::KwDeriving,
        Self::KwVia,
        Self::KwStock,
        Self::KwAnyclass,
        Self::KwDefault,
        Self::KwInfix,
        Self::KwInfixl,
        Self::KwInfixr,
        Self::KwForall,
        Self::KwForeign,
        Self::KwExport,
        Self::KwPattern,
        Self::KwRole,
        Self::KwNominal,
        Self::KwRepresentational,
        Self::KwPhantom,
        Self::KwGroup,
        Self::KwBy,
        Self::KwUsing,
        Self::LParen,
        Self::RParen,
        Self::LBracket,
        Self::RBracket,
        Self::LBrace,
        Self::RBrace,
        Self::Comma,
        Self::Semicolon,
        Self::Equals,
        Self::Arrow,
        Self::LeftArrow,
        Self::FatArrow,
        Self::DoubleColon,
        Self::Pipe,
        Self::Backslash,
        Self::At,
        Self::Tilde,
        Self::Bang,
        Self::Dot,
        Self::DotDot,
        Self::Backtick,
        Self::Underscore,
        Self::Minus,
        Self::Dollar,
        Self::PunctLex,
        Self::ErrorLex,
    ];

    /// Compact bit position (`0..82`) for [`HaskellTokenMask`].
    #[must_use = "returns the bit index of this Haskell token kind"]
    #[inline]
    pub const fn bit_index(self) -> HaskellTokenBitIndex {
        let idx = match self {
            Self::Comment => 0_u32,
            Self::Haddock => 1_u32,
            Self::Cpp => 2_u32,
            Self::PragmaLex => 3_u32,
            Self::VariableLex => 4_u32,
            Self::ConstructorLex => 5_u32,
            Self::OperatorLex => 6_u32,
            Self::ConstructorOperatorLex => 7_u32,
            Self::IntegerLex => 8_u32,
            Self::FloatLex => 9_u32,
            Self::CharLex => 10_u32,
            Self::StringLex => 11_u32,
            Self::ModuleIdLex => 12_u32,
            Self::QuasiquoteBodyLex => 13_u32,
            Self::KwIf => 14_u32,
            Self::KwThen => 15_u32,
            Self::KwElse => 16_u32,
            Self::KwCase => 17_u32,
            Self::KwCases => 18_u32,
            Self::KwOf => 19_u32,
            Self::KwDo => 20_u32,
            Self::KwMdo => 21_u32,
            Self::KwRec => 22_u32,
            Self::KwLet => 23_u32,
            Self::KwIn => 24_u32,
            Self::KwWhere => 25_u32,
            Self::KwModule => 26_u32,
            Self::KwImport => 27_u32,
            Self::KwQualified => 28_u32,
            Self::KwAs => 29_u32,
            Self::KwHiding => 30_u32,
            Self::KwData => 31_u32,
            Self::KwNewtype => 32_u32,
            Self::KwType => 33_u32,
            Self::KwFamily => 34_u32,
            Self::KwClass => 35_u32,
            Self::KwInstance => 36_u32,
            Self::KwDeriving => 37_u32,
            Self::KwVia => 38_u32,
            Self::KwStock => 39_u32,
            Self::KwAnyclass => 40_u32,
            Self::KwDefault => 41_u32,
            Self::KwInfix => 42_u32,
            Self::KwInfixl => 43_u32,
            Self::KwInfixr => 44_u32,
            Self::KwForall => 45_u32,
            Self::KwForeign => 46_u32,
            Self::KwExport => 47_u32,
            Self::KwPattern => 48_u32,
            Self::KwRole => 49_u32,
            Self::KwNominal => 50_u32,
            Self::KwRepresentational => 51_u32,
            Self::KwPhantom => 52_u32,
            Self::KwGroup => 53_u32,
            Self::KwBy => 54_u32,
            Self::KwUsing => 55_u32,
            Self::LParen => 56_u32,
            Self::RParen => 57_u32,
            Self::LBracket => 58_u32,
            Self::RBracket => 59_u32,
            Self::LBrace => 60_u32,
            Self::RBrace => 61_u32,
            Self::Comma => 62_u32,
            Self::Semicolon => 63_u32,
            Self::Equals => 64_u32,
            Self::Arrow => 65_u32,
            Self::LeftArrow => 66_u32,
            Self::FatArrow => 67_u32,
            Self::DoubleColon => 68_u32,
            Self::Pipe => 69_u32,
            Self::Backslash => 70_u32,
            Self::At => 71_u32,
            Self::Tilde => 72_u32,
            Self::Bang => 73_u32,
            Self::Dot => 74_u32,
            Self::DotDot => 75_u32,
            Self::Backtick => 76_u32,
            Self::Underscore => 77_u32,
            Self::Minus => 78_u32,
            Self::Dollar => 79_u32,
            Self::PunctLex => 80_u32,
            Self::ErrorLex => 81_u32,
        };
        HaskellTokenBitIndex(idx)
    }
}

/// Compact 128-bit bitset recording which [`HaskellTokenKind`] tokens occurred during lexing.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HaskellTokenMask(u128);

impl HaskellTokenMask {
    /// Empty mask with zero token bits set.
    pub const EMPTY: Self = Self(0_u128);

    /// Construct a mask from raw 128-bit token flags.
    #[must_use = "returns the constructed Haskell token bitset"]
    #[inline]
    pub const fn from_bits(bits: HaskellTokenMaskBits) -> Self {
        Self(bits.0)
    }

    /// Record presence of `token` in O(1).
    #[inline]
    pub const fn insert(&mut self, token: HaskellTokenKind) {
        self.0 |= 1_u128 << token.bit_index().0;
    }

    /// Check whether `token` appeared during lexing in O(1).
    #[must_use = "returns whether the Haskell token kind was observed"]
    #[inline]
    pub const fn contains(self, token: HaskellTokenKind) -> HaskellFlag {
        if (self.0 & (1_u128 << token.bit_index().0)) != 0_u128 {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        }
    }
}

impl From<HaskellTokenMask> for u128 {
    #[inline]
    fn from(mask: HaskellTokenMask) -> Self {
        mask.0
    }
}

const _: () = assert!(
    size_of::<HaskellTokenKind>() == 1_usize,
    "HaskellTokenKind must be 1 byte"
);
