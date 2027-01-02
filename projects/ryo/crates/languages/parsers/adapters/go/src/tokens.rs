//! Compact 1-byte Go 1.24 lexical token, operator, bitset, and pre-lexed token schemas.

use crate::constants::STR_FLAG_ESCAPED;
use crate::schema::{LexFlags, TokenBitIndex, TokenMaskBits};
use crate::syntax::{LexFlag, WhitespacePresence};
use ryo_parser::tree::schema::SourceOffset;
use ryo_parser::tree::types::SourceSpan;

/// Compact 1-byte Go lexical token vocabulary (comments, operators, delimiters, quotes, keywords).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Token {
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

impl Token {
    /// Total number of Go lexical token kinds.
    pub const COUNT: usize = 76_usize;

    /// Ordered table of all [`Token`] variants indexed by discriminant.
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

    /// Compact bit position (`0..76`) for [`Mask`].
    #[must_use = "returns the bit index of this Go token kind"]
    #[inline]
    pub const fn bit_index(self) -> TokenBitIndex {
        TokenBitIndex(match self {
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
pub enum Operator {
    /// Node carries no operator token.
    None,
    /// Node carries this Go operator or punctuation token.
    Token(Token),
}

/// Compact 128-bit bitset recording which [`Token`] tokens occurred during lexing.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Mask(u128);

impl Mask {
    /// Empty mask with zero token bits set.
    pub const EMPTY: Self = Self(0_u128);

    /// Construct a mask from raw 128-bit token flags.
    #[must_use = "returns the constructed Go token bitset"]
    #[inline]
    pub const fn from_bits(bits: TokenMaskBits) -> Self {
        Self(bits.0)
    }

    /// Record presence of `token` in O(1).
    #[inline]
    pub const fn insert(&mut self, token: Token) {
        self.0 |= 1_u128 << token.bit_index().0;
    }

    /// Check whether `token` appeared during lexing in O(1).
    #[must_use = "returns whether the Go token kind was observed"]
    #[inline]
    pub const fn contains(self, token: Token) -> LexFlag {
        if (self.0 & (1_u128 << token.bit_index().0)) != 0_u128 {
            LexFlag::Yes
        } else {
            LexFlag::No
        }
    }
}

impl From<Mask> for u128 {
    #[inline]
    fn from(mask: Mask) -> Self {
        mask.0
    }
}

/// Lexical token kind emitted by the standalone pure-Rust Go 1.24 lexer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LexKind {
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

impl LexKind {
    /// Map a lexical token kind to its direct vocabulary [`Token`], if any.
    #[must_use = "returns the corresponding Token when this lexical token is punctuation or keyword"]
    #[inline]
    pub const fn to_token_kind(self) -> Operator {
        match self {
            Self::Add => Operator::Token(Token::Add),
            Self::Sub => Operator::Token(Token::Sub),
            Self::Mul => Operator::Token(Token::Mul),
            Self::Quo => Operator::Token(Token::Quo),
            Self::Rem => Operator::Token(Token::Rem),
            Self::And => Operator::Token(Token::And),
            Self::Or => Operator::Token(Token::Or),
            Self::Xor => Operator::Token(Token::Xor),
            Self::Shl => Operator::Token(Token::Shl),
            Self::Shr => Operator::Token(Token::Shr),
            Self::AndNot => Operator::Token(Token::AndNot),
            Self::AddAssign => Operator::Token(Token::AddAssign),
            Self::SubAssign => Operator::Token(Token::SubAssign),
            Self::MulAssign => Operator::Token(Token::MulAssign),
            Self::QuoAssign => Operator::Token(Token::QuoAssign),
            Self::RemAssign => Operator::Token(Token::RemAssign),
            Self::AndAssign => Operator::Token(Token::AndAssign),
            Self::OrAssign => Operator::Token(Token::OrAssign),
            Self::XorAssign => Operator::Token(Token::XorAssign),
            Self::ShlAssign => Operator::Token(Token::ShlAssign),
            Self::ShrAssign => Operator::Token(Token::ShrAssign),
            Self::AndNotAssign => Operator::Token(Token::AndNotAssign),
            Self::Land => Operator::Token(Token::Land),
            Self::Lor => Operator::Token(Token::Lor),
            Self::Arrow => Operator::Token(Token::Arrow),
            Self::Inc => Operator::Token(Token::Inc),
            Self::Dec => Operator::Token(Token::Dec),
            Self::Eql => Operator::Token(Token::Eql),
            Self::Lss => Operator::Token(Token::Lss),
            Self::Gtr => Operator::Token(Token::Gtr),
            Self::Assign => Operator::Token(Token::Assign),
            Self::Not => Operator::Token(Token::Not),
            Self::Neq => Operator::Token(Token::Neq),
            Self::Leq => Operator::Token(Token::Leq),
            Self::Geq => Operator::Token(Token::Geq),
            Self::Define => Operator::Token(Token::Define),
            Self::Ellipsis => Operator::Token(Token::Ellipsis),
            Self::Lparen => Operator::Token(Token::Lparen),
            Self::Lbrack => Operator::Token(Token::Lbrack),
            Self::Lbrace => Operator::Token(Token::Lbrace),
            Self::Comma => Operator::Token(Token::Comma),
            Self::Period => Operator::Token(Token::Period),
            Self::Rparen => Operator::Token(Token::Rparen),
            Self::Rbrack => Operator::Token(Token::Rbrack),
            Self::Rbrace => Operator::Token(Token::Rbrace),
            Self::Semi => Operator::Token(Token::Semicolon),
            Self::Colon => Operator::Token(Token::Colon),
            Self::Tilde => Operator::Token(Token::Tilde),
            Self::KwBreak => Operator::Token(Token::Break),
            Self::KwCase => Operator::Token(Token::Case),
            Self::KwChan => Operator::Token(Token::Chan),
            Self::KwConst => Operator::Token(Token::Const),
            Self::KwContinue => Operator::Token(Token::Continue),
            Self::KwDefault => Operator::Token(Token::Default),
            Self::KwDefer => Operator::Token(Token::Defer),
            Self::KwElse => Operator::Token(Token::Else),
            Self::KwFallthrough => Operator::Token(Token::Fallthrough),
            Self::KwFor => Operator::Token(Token::For),
            Self::KwFunc => Operator::Token(Token::Func),
            Self::KwGo => Operator::Token(Token::Go),
            Self::KwGoto => Operator::Token(Token::Goto),
            Self::KwIf => Operator::Token(Token::If),
            Self::KwImport => Operator::Token(Token::Import),
            Self::KwInterface => Operator::Token(Token::Interface),
            Self::KwMap => Operator::Token(Token::Map),
            Self::KwPackage => Operator::Token(Token::Package),
            Self::KwRange => Operator::Token(Token::Range),
            Self::KwReturn => Operator::Token(Token::Return),
            Self::KwSelect => Operator::Token(Token::Select),
            Self::KwStruct => Operator::Token(Token::Struct),
            Self::KwSwitch => Operator::Token(Token::Switch),
            Self::KwType => Operator::Token(Token::Type),
            Self::KwVar => Operator::Token(Token::Var),
            Self::Eof
            | Self::AsiSemi
            | Self::Ident
            | Self::IntLit
            | Self::FloatLit
            | Self::ImagLit
            | Self::RuneLit
            | Self::StringLit
            | Self::RawStringLit => Operator::None,
        }
    }
}

/// Compact 12-byte Go lexical token stored in the reusable worker token buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LexToken {
    /// Inclusive UTF-8 start byte offset in the parsed source buffer.
    pub start: SourceOffset,
    /// Exclusive UTF-8 end byte offset in the parsed source buffer.
    pub end: SourceOffset,
    /// Lexical token kind.
    pub kind: LexKind,
    /// Compact metadata bits (bit 0: interpreted string contains backslash escape).
    pub flags: LexFlags,
}

impl LexToken {
    /// Construct a half-open [`SourceSpan`] for this lexical token.
    #[must_use = "returns the token byte span"]
    #[inline]
    pub const fn span(self) -> SourceSpan {
        SourceSpan { start: self.start, end: self.end }
    }

    /// Whether this interpreted string token contains backslash escape sequences.
    #[must_use = "returns whether this string token contains backslash escapes"]
    #[inline]
    pub const fn is_escaped_string(self) -> LexFlag {
        self.flags.has_any(LexFlags(STR_FLAG_ESCAPED))
    }
}

/// Copyable lexical summary returned in `ParsedTree::extra` after parsing one Go source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseSummary {
    /// Exact bitset of Go lexical tokens observed while lexing this source file.
    pub tokens: Mask,
    /// Whether any ASCII whitespace byte appeared in this source file.
    pub whitespace: WhitespacePresence,
    /// Leading UTF-8 BOM byte width (`0` or `3`).
    pub bom_len: SourceOffset,
}

const _: () = assert!(size_of::<Token>() == 1_usize, "Token must be 1 byte");
const _: () = assert!(size_of::<Operator>() == 1_usize, "Operator must be 1 byte");
