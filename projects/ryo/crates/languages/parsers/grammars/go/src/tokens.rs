//! Compact 1-byte Go 1.24 lexical token, operator, bitset, and pre-lexed token schemas.

use crate::constants::STR_FLAG_ESCAPED;
use crate::schema::{GoLexFlags, GoTokenBitIndex, GoTokenMaskBits};
use crate::syntax::{GoFlag, GoWhitespacePresence};
use ryo_parser::{SourceOffset, SourceSpan};

/// Compact 1-byte Go lexical token vocabulary (comments, operators, delimiters, quotes, keywords).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GoTokenKind {
    /// Line or block comment (`//...` or `/*...*/`).
    Comment = 0,
    /// `+`.
    Add = 1,
    /// `-`.
    Sub = 2,
    /// `*`.
    Mul = 3,
    /// `/`.
    Quo = 4,
    /// `%`.
    Rem = 5,
    /// `&`.
    And = 6,
    /// `|`.
    Or = 7,
    /// `^`.
    Xor = 8,
    /// `<<`.
    Shl = 9,
    /// `>>`.
    Shr = 10,
    /// `&^`.
    AndNot = 11,
    /// `+=`.
    AddAssign = 12,
    /// `-=`.
    SubAssign = 13,
    /// `*=`.
    MulAssign = 14,
    /// `/=`.
    QuoAssign = 15,
    /// `%=`.
    RemAssign = 16,
    /// `&=`.
    AndAssign = 17,
    /// `|=`.
    OrAssign = 18,
    /// `^=`.
    XorAssign = 19,
    /// `<<=`.
    ShlAssign = 20,
    /// `>>=`.
    ShrAssign = 21,
    /// `&^=`.
    AndNotAssign = 22,
    /// `&&`.
    Land = 23,
    /// `||`.
    Lor = 24,
    /// `<-`.
    Arrow = 25,
    /// `++`.
    Inc = 26,
    /// `--`.
    Dec = 27,
    /// `==`.
    Eql = 28,
    /// `<`.
    Lss = 29,
    /// `>`.
    Gtr = 30,
    /// `=`.
    Assign = 31,
    /// `!`.
    Not = 32,
    /// `!=`.
    Neq = 33,
    /// `<=`.
    Leq = 34,
    /// `>=`.
    Geq = 35,
    /// `:=`.
    Define = 36,
    /// `...`.
    Ellipsis = 37,
    /// `(`.
    Lparen = 38,
    /// `[`.
    Lbrack = 39,
    /// `{`.
    Lbrace = 40,
    /// `,`.
    Comma = 41,
    /// `.`.
    Period = 42,
    /// `)`.
    Rparen = 43,
    /// `]`.
    Rbrack = 44,
    /// `}`.
    Rbrace = 45,
    /// `;`.
    Semicolon = 46,
    /// `:`.
    Colon = 47,
    /// `~`.
    Tilde = 48,
    /// `"`.
    DoubleQuote = 49,
    /// `` ` ``.
    Backtick = 50,
    /// `break`.
    Break = 51,
    /// `case`.
    Case = 52,
    /// `chan`.
    Chan = 53,
    /// `const`.
    Const = 54,
    /// `continue`.
    Continue = 55,
    /// `default`.
    Default = 56,
    /// `defer`.
    Defer = 57,
    /// `else`.
    Else = 58,
    /// `fallthrough`.
    Fallthrough = 59,
    /// `for`.
    For = 60,
    /// `func`.
    Func = 61,
    /// `go`.
    Go = 62,
    /// `goto`.
    Goto = 63,
    /// `if`.
    If = 64,
    /// `import`.
    Import = 65,
    /// `interface`.
    Interface = 66,
    /// `map`.
    Map = 67,
    /// `package`.
    Package = 68,
    /// `range`.
    Range = 69,
    /// `return`.
    Return = 70,
    /// `select`.
    Select = 71,
    /// `struct`.
    Struct = 72,
    /// `switch`.
    Switch = 73,
    /// `type`.
    Type = 74,
    /// `var`.
    Var = 75,
}

impl GoTokenKind {
    /// Total number of Go lexical token kinds.
    pub const COUNT: usize = 76_usize;

    /// Ordered table of all [`GoTokenKind`] variants indexed by discriminant.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Comment,
        Self::Add,
        Self::Sub,
        Self::Mul,
        Self::Quo,
        Self::Rem,
        Self::And,
        Self::Or,
        Self::Xor,
        Self::Shl,
        Self::Shr,
        Self::AndNot,
        Self::AddAssign,
        Self::SubAssign,
        Self::MulAssign,
        Self::QuoAssign,
        Self::RemAssign,
        Self::AndAssign,
        Self::OrAssign,
        Self::XorAssign,
        Self::ShlAssign,
        Self::ShrAssign,
        Self::AndNotAssign,
        Self::Land,
        Self::Lor,
        Self::Arrow,
        Self::Inc,
        Self::Dec,
        Self::Eql,
        Self::Lss,
        Self::Gtr,
        Self::Assign,
        Self::Not,
        Self::Neq,
        Self::Leq,
        Self::Geq,
        Self::Define,
        Self::Ellipsis,
        Self::Lparen,
        Self::Lbrack,
        Self::Lbrace,
        Self::Comma,
        Self::Period,
        Self::Rparen,
        Self::Rbrack,
        Self::Rbrace,
        Self::Semicolon,
        Self::Colon,
        Self::Tilde,
        Self::DoubleQuote,
        Self::Backtick,
        Self::Break,
        Self::Case,
        Self::Chan,
        Self::Const,
        Self::Continue,
        Self::Default,
        Self::Defer,
        Self::Else,
        Self::Fallthrough,
        Self::For,
        Self::Func,
        Self::Go,
        Self::Goto,
        Self::If,
        Self::Import,
        Self::Interface,
        Self::Map,
        Self::Package,
        Self::Range,
        Self::Return,
        Self::Select,
        Self::Struct,
        Self::Switch,
        Self::Type,
        Self::Var,
    ];

    /// Compact bit position (`0..76`) for [`GoTokenMask`].
    #[must_use = "returns the bit index of this Go token kind"]
    #[inline]
    pub const fn bit_index(self) -> GoTokenBitIndex {
        GoTokenBitIndex(match self {
            Self::Comment => 0_u32,
            Self::Add => 1_u32,
            Self::Sub => 2_u32,
            Self::Mul => 3_u32,
            Self::Quo => 4_u32,
            Self::Rem => 5_u32,
            Self::And => 6_u32,
            Self::Or => 7_u32,
            Self::Xor => 8_u32,
            Self::Shl => 9_u32,
            Self::Shr => 10_u32,
            Self::AndNot => 11_u32,
            Self::AddAssign => 12_u32,
            Self::SubAssign => 13_u32,
            Self::MulAssign => 14_u32,
            Self::QuoAssign => 15_u32,
            Self::RemAssign => 16_u32,
            Self::AndAssign => 17_u32,
            Self::OrAssign => 18_u32,
            Self::XorAssign => 19_u32,
            Self::ShlAssign => 20_u32,
            Self::ShrAssign => 21_u32,
            Self::AndNotAssign => 22_u32,
            Self::Land => 23_u32,
            Self::Lor => 24_u32,
            Self::Arrow => 25_u32,
            Self::Inc => 26_u32,
            Self::Dec => 27_u32,
            Self::Eql => 28_u32,
            Self::Lss => 29_u32,
            Self::Gtr => 30_u32,
            Self::Assign => 31_u32,
            Self::Not => 32_u32,
            Self::Neq => 33_u32,
            Self::Leq => 34_u32,
            Self::Geq => 35_u32,
            Self::Define => 36_u32,
            Self::Ellipsis => 37_u32,
            Self::Lparen => 38_u32,
            Self::Lbrack => 39_u32,
            Self::Lbrace => 40_u32,
            Self::Comma => 41_u32,
            Self::Period => 42_u32,
            Self::Rparen => 43_u32,
            Self::Rbrack => 44_u32,
            Self::Rbrace => 45_u32,
            Self::Semicolon => 46_u32,
            Self::Colon => 47_u32,
            Self::Tilde => 48_u32,
            Self::DoubleQuote => 49_u32,
            Self::Backtick => 50_u32,
            Self::Break => 51_u32,
            Self::Case => 52_u32,
            Self::Chan => 53_u32,
            Self::Const => 54_u32,
            Self::Continue => 55_u32,
            Self::Default => 56_u32,
            Self::Defer => 57_u32,
            Self::Else => 58_u32,
            Self::Fallthrough => 59_u32,
            Self::For => 60_u32,
            Self::Func => 61_u32,
            Self::Go => 62_u32,
            Self::Goto => 63_u32,
            Self::If => 64_u32,
            Self::Import => 65_u32,
            Self::Interface => 66_u32,
            Self::Map => 67_u32,
            Self::Package => 68_u32,
            Self::Range => 69_u32,
            Self::Return => 70_u32,
            Self::Select => 71_u32,
            Self::Struct => 72_u32,
            Self::Switch => 73_u32,
            Self::Type => 74_u32,
            Self::Var => 75_u32,
        })
    }
}

/// Compact 1-byte optional operator token associated with a flat Go AST node (zero `Option`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GoOperator {
    /// Node carries no operator token.
    None,
    /// Node carries this Go operator or punctuation token.
    Token(GoTokenKind),
}

/// Compact 128-bit bitset recording which [`GoTokenKind`] tokens occurred during lexing.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GoTokenMask(u128);

impl GoTokenMask {
    /// Empty mask with zero token bits set.
    pub const EMPTY: Self = Self(0_u128);

    /// Construct a mask from raw 128-bit token flags.
    #[must_use = "returns the constructed Go token bitset"]
    #[inline]
    pub const fn from_bits(bits: GoTokenMaskBits) -> Self {
        Self(bits.0)
    }

    /// Record presence of `token` in O(1).
    #[inline]
    pub const fn insert(&mut self, token: GoTokenKind) {
        self.0 |= 1_u128 << token.bit_index().0;
    }

    /// Check whether `token` appeared during lexing in O(1).
    #[must_use = "returns whether the Go token kind was observed"]
    #[inline]
    pub const fn contains(self, token: GoTokenKind) -> GoFlag {
        if (self.0 & (1_u128 << token.bit_index().0)) != 0_u128 {
            GoFlag::Yes
        } else {
            GoFlag::No
        }
    }
}

impl From<GoTokenMask> for u128 {
    #[inline]
    fn from(mask: GoTokenMask) -> Self {
        mask.0
    }
}

/// Lexical token kind emitted by the standalone pure-Rust Go 1.24 lexer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum GoLexKind {
    /// End of file sentinel.
    Eof,
    /// Synthetic semicolon produced by Go's automatic semicolon insertion (ASI).
    AsiSemi,
    /// Identifier (`foo`, `_`, `nil`, `true`, `false`, `iota`, etc.).
    Ident,
    /// Integer literal (`42`, `0xFF`, `0b1010`, `0o755`, `0755`).
    IntLit,
    /// Floating-point literal (`3.14`, `.5`, `1e-5`, `0x1p-2`).
    FloatLit,
    /// Imaginary literal (`1i`, `3.14i`, `0x1p2i`).
    ImagLit,
    /// Rune literal (`'a'`, `'\n'`, `'\u1234'`).
    RuneLit,
    /// Interpreted double-quoted string literal (`"..."`).
    StringLit,
    /// Raw backtick string literal (`` `...` ``).
    RawStringLit,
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
    /// Explicit `;`.
    Semi,
    /// `:`.
    Colon,
    /// `~`.
    Tilde,
    /// `break`.
    KwBreak,
    /// `case`.
    KwCase,
    /// `chan`.
    KwChan,
    /// `const`.
    KwConst,
    /// `continue`.
    KwContinue,
    /// `default`.
    KwDefault,
    /// `defer`.
    KwDefer,
    /// `else`.
    KwElse,
    /// `fallthrough`.
    KwFallthrough,
    /// `for`.
    KwFor,
    /// `func`.
    KwFunc,
    /// `go`.
    KwGo,
    /// `goto`.
    KwGoto,
    /// `if`.
    KwIf,
    /// `import`.
    KwImport,
    /// `interface`.
    KwInterface,
    /// `map`.
    KwMap,
    /// `package`.
    KwPackage,
    /// `range`.
    KwRange,
    /// `return`.
    KwReturn,
    /// `select`.
    KwSelect,
    /// `struct`.
    KwStruct,
    /// `switch`.
    KwSwitch,
    /// `type`.
    KwType,
    /// `var`.
    KwVar,
}

impl GoLexKind {
    /// Map a lexical token kind to its direct vocabulary [`GoTokenKind`], if any.
    #[must_use = "returns the corresponding GoTokenKind when this lexical token is punctuation or keyword"]
    #[inline]
    pub const fn to_token_kind(self) -> GoOperator {
        match self {
            Self::Add => GoOperator::Token(GoTokenKind::Add),
            Self::Sub => GoOperator::Token(GoTokenKind::Sub),
            Self::Mul => GoOperator::Token(GoTokenKind::Mul),
            Self::Quo => GoOperator::Token(GoTokenKind::Quo),
            Self::Rem => GoOperator::Token(GoTokenKind::Rem),
            Self::And => GoOperator::Token(GoTokenKind::And),
            Self::Or => GoOperator::Token(GoTokenKind::Or),
            Self::Xor => GoOperator::Token(GoTokenKind::Xor),
            Self::Shl => GoOperator::Token(GoTokenKind::Shl),
            Self::Shr => GoOperator::Token(GoTokenKind::Shr),
            Self::AndNot => GoOperator::Token(GoTokenKind::AndNot),
            Self::AddAssign => GoOperator::Token(GoTokenKind::AddAssign),
            Self::SubAssign => GoOperator::Token(GoTokenKind::SubAssign),
            Self::MulAssign => GoOperator::Token(GoTokenKind::MulAssign),
            Self::QuoAssign => GoOperator::Token(GoTokenKind::QuoAssign),
            Self::RemAssign => GoOperator::Token(GoTokenKind::RemAssign),
            Self::AndAssign => GoOperator::Token(GoTokenKind::AndAssign),
            Self::OrAssign => GoOperator::Token(GoTokenKind::OrAssign),
            Self::XorAssign => GoOperator::Token(GoTokenKind::XorAssign),
            Self::ShlAssign => GoOperator::Token(GoTokenKind::ShlAssign),
            Self::ShrAssign => GoOperator::Token(GoTokenKind::ShrAssign),
            Self::AndNotAssign => GoOperator::Token(GoTokenKind::AndNotAssign),
            Self::Land => GoOperator::Token(GoTokenKind::Land),
            Self::Lor => GoOperator::Token(GoTokenKind::Lor),
            Self::Arrow => GoOperator::Token(GoTokenKind::Arrow),
            Self::Inc => GoOperator::Token(GoTokenKind::Inc),
            Self::Dec => GoOperator::Token(GoTokenKind::Dec),
            Self::Eql => GoOperator::Token(GoTokenKind::Eql),
            Self::Lss => GoOperator::Token(GoTokenKind::Lss),
            Self::Gtr => GoOperator::Token(GoTokenKind::Gtr),
            Self::Assign => GoOperator::Token(GoTokenKind::Assign),
            Self::Not => GoOperator::Token(GoTokenKind::Not),
            Self::Neq => GoOperator::Token(GoTokenKind::Neq),
            Self::Leq => GoOperator::Token(GoTokenKind::Leq),
            Self::Geq => GoOperator::Token(GoTokenKind::Geq),
            Self::Define => GoOperator::Token(GoTokenKind::Define),
            Self::Ellipsis => GoOperator::Token(GoTokenKind::Ellipsis),
            Self::Lparen => GoOperator::Token(GoTokenKind::Lparen),
            Self::Lbrack => GoOperator::Token(GoTokenKind::Lbrack),
            Self::Lbrace => GoOperator::Token(GoTokenKind::Lbrace),
            Self::Comma => GoOperator::Token(GoTokenKind::Comma),
            Self::Period => GoOperator::Token(GoTokenKind::Period),
            Self::Rparen => GoOperator::Token(GoTokenKind::Rparen),
            Self::Rbrack => GoOperator::Token(GoTokenKind::Rbrack),
            Self::Rbrace => GoOperator::Token(GoTokenKind::Rbrace),
            Self::Semi => GoOperator::Token(GoTokenKind::Semicolon),
            Self::Colon => GoOperator::Token(GoTokenKind::Colon),
            Self::Tilde => GoOperator::Token(GoTokenKind::Tilde),
            Self::KwBreak => GoOperator::Token(GoTokenKind::Break),
            Self::KwCase => GoOperator::Token(GoTokenKind::Case),
            Self::KwChan => GoOperator::Token(GoTokenKind::Chan),
            Self::KwConst => GoOperator::Token(GoTokenKind::Const),
            Self::KwContinue => GoOperator::Token(GoTokenKind::Continue),
            Self::KwDefault => GoOperator::Token(GoTokenKind::Default),
            Self::KwDefer => GoOperator::Token(GoTokenKind::Defer),
            Self::KwElse => GoOperator::Token(GoTokenKind::Else),
            Self::KwFallthrough => GoOperator::Token(GoTokenKind::Fallthrough),
            Self::KwFor => GoOperator::Token(GoTokenKind::For),
            Self::KwFunc => GoOperator::Token(GoTokenKind::Func),
            Self::KwGo => GoOperator::Token(GoTokenKind::Go),
            Self::KwGoto => GoOperator::Token(GoTokenKind::Goto),
            Self::KwIf => GoOperator::Token(GoTokenKind::If),
            Self::KwImport => GoOperator::Token(GoTokenKind::Import),
            Self::KwInterface => GoOperator::Token(GoTokenKind::Interface),
            Self::KwMap => GoOperator::Token(GoTokenKind::Map),
            Self::KwPackage => GoOperator::Token(GoTokenKind::Package),
            Self::KwRange => GoOperator::Token(GoTokenKind::Range),
            Self::KwReturn => GoOperator::Token(GoTokenKind::Return),
            Self::KwSelect => GoOperator::Token(GoTokenKind::Select),
            Self::KwStruct => GoOperator::Token(GoTokenKind::Struct),
            Self::KwSwitch => GoOperator::Token(GoTokenKind::Switch),
            Self::KwType => GoOperator::Token(GoTokenKind::Type),
            Self::KwVar => GoOperator::Token(GoTokenKind::Var),
            Self::Eof
            | Self::AsiSemi
            | Self::Ident
            | Self::IntLit
            | Self::FloatLit
            | Self::ImagLit
            | Self::RuneLit
            | Self::StringLit
            | Self::RawStringLit => GoOperator::None,
        }
    }
}

/// Compact 12-byte Go lexical token stored in the reusable worker token buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoLexToken {
    /// Inclusive UTF-8 start byte offset in the parsed source buffer.
    pub start: SourceOffset,
    /// Exclusive UTF-8 end byte offset in the parsed source buffer.
    pub end: SourceOffset,
    /// Lexical token kind.
    pub kind: GoLexKind,
    /// Compact metadata bits (bit 0: interpreted string contains backslash escape).
    pub flags: GoLexFlags,
}

impl GoLexToken {
    /// Construct a half-open [`SourceSpan`] for this lexical token.
    #[must_use = "returns the token byte span"]
    #[inline]
    pub const fn span(self) -> SourceSpan {
        SourceSpan::new(self.start, self.end)
    }

    /// Whether this interpreted string token contains backslash escape sequences.
    #[must_use = "returns whether this string token contains backslash escapes"]
    #[inline]
    pub const fn is_escaped_string(self) -> GoFlag {
        self.flags.has_any(GoLexFlags(STR_FLAG_ESCAPED))
    }
}

/// Copyable lexical summary returned in `ParsedTree::extra` after parsing one Go source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoParseSummary {
    /// Exact bitset of Go lexical tokens observed while lexing this source file.
    pub tokens: GoTokenMask,
    /// Whether any ASCII whitespace byte appeared in this source file.
    pub whitespace: GoWhitespacePresence,
    /// Leading UTF-8 BOM byte width (`0` or `3`).
    pub bom_len: SourceOffset,
}

const _: () = assert!(
    size_of::<GoTokenKind>() == 1_usize,
    "GoTokenKind must be 1 byte"
);
const _: () = assert!(
    size_of::<GoOperator>() == 1_usize,
    "GoOperator must be 1 byte"
);
