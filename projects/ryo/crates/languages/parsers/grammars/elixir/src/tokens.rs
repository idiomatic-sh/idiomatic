//! Compact 1-byte Elixir lexical token kinds, pre-lexed tokens, vocabulary, and 128-bit bitset.

use crate::schema::{ElixirLexFlags, ElixirTokenBitIndex};
use crate::syntax::{ElixirFlag, ElixirWhitespacePresence};
use ryo_parser::SourceOffset;

/// Lexical token kind emitted by the pure-Rust iterative Elixir lexer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ElixirLexKind {
    /// End-of-file sentinel.
    Eof,
    /// Lowercase or underscore identifier (`foo`, `_x`, `bar?`, `baz!`).
    Ident,
    /// Capitalized module alias segment (`Foo`).
    Alias,
    /// Unquoted atom literal (`:ok`, `:Foo`, `:==`, `:<<>>`).
    Atom,
    /// Unquoted keyword key (`foo:`, `do:`, `+:`).
    Keyword,
    /// Integer literal (`42`, `1_000`, `0x10`, `0o755`, `0b1010`).
    Integer,
    /// Floating-point literal (`3.14`, `1.0e-5`).
    Float,
    /// Character codepoint literal (`?a`, `?\n`, `?\u{1F600}`).
    Char,
    /// Ellipsis identifier `...`.
    Ellipsis,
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
    /// Map prefix `%`.
    Percent,
    /// Comma `,`.
    Comma,
    /// Semicolon `;`.
    Semicolon,
    /// Colon `:`.
    Colon,
    /// Opening delimiter of a double-quoted string or heredoc (`"` or `"""`).
    StringStart,
    /// Opening delimiter of a single-quoted charlist or heredoc (`'` or `'''`).
    CharlistStart,
    /// Opening `:` prefix of a quoted atom (`:"..."` or `:'...'`).
    QuotedAtomColon,
    /// Opening `~` prefix of a sigil.
    SigilTilde,
    /// Leading sigil name letter(s) (`r`, `s`, `H`, `SQL`).
    SigilName,
    /// Opening delimiter of a sigil (`/`, `(`, `"""`, etc.).
    SigilOpen,
    /// Literal text chunk inside a quoted literal or sigil.
    QuotedContent,
    /// Backslash escape sequence inside a quoted literal or lowercase sigil.
    EscapeSequence,
    /// Opening `#{` of a string/charlist/sigil interpolation.
    InterpStart,
    /// Closing `}` of a string/charlist/sigil interpolation.
    InterpEnd,
    /// Closing delimiter of a string, charlist, quoted atom, quoted keyword, or sigil.
    QuotedEnd,
    /// Trailing sigil modifiers (`iu`, `a`, etc.).
    SigilModifiers,
}

/// Compact 12-byte Elixir lexical token stored in reusable parser storage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElixirLexToken {
    /// Full-source inclusive UTF-8 start byte offset.
    pub start: SourceOffset,
    /// Full-source exclusive UTF-8 end byte offset.
    pub end: SourceOffset,
    /// Lexical token kind.
    pub kind: ElixirLexKind,
    /// Whitespace adjacency and quoted-delimiter metadata flags.
    pub flags: ElixirLexFlags,
}

/// Compact 1-byte Elixir lexical token vocabulary (`97` variants, matching [`ElixirTokenMask`] bits).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ElixirTokenKind {
    /// Line comment `# ...` trivia.
    Comment = 0,
    /// Lexical token for an `identifier` leaf.
    IdentifierLex = 1,
    /// Lexical token for an `alias` leaf.
    AliasLex = 2,
    /// Lexical token for an `atom` leaf.
    AtomLex = 3,
    /// Lexical token for a `keyword` leaf.
    KeywordLex = 4,
    /// Lexical token for an `integer` leaf.
    IntegerLex = 5,
    /// Lexical token for a `float` leaf.
    FloatLex = 6,
    /// Lexical token for a `char` leaf.
    CharLex = 7,
    /// Lexical token for a `boolean` leaf.
    BooleanLex = 8,
    /// Lexical token for a `nil` leaf.
    NilLex = 9,
    /// Lexical token for an `operator_identifier` leaf.
    OperatorIdentifierLex = 10,
    /// Lexical token for a `quoted_content` leaf.
    QuotedContentLex = 11,
    /// Lexical token for an `escape_sequence` leaf.
    EscapeSequenceLex = 12,
    /// Lexical token for a `sigil_name` leaf.
    SigilNameLex = 13,
    /// Lexical token for a `sigil_modifiers` leaf.
    SigilModifiersLex = 14,
    /// Keyword `do`.
    KwDo = 15,
    /// Keyword `end`.
    KwEnd = 16,
    /// Keyword `fn`.
    KwFn = 17,
    /// Keyword `after`.
    KwAfter = 18,
    /// Keyword `catch`.
    KwCatch = 19,
    /// Keyword `else`.
    KwElse = 20,
    /// Keyword `rescue`.
    KwRescue = 21,
    /// Keyword `true`.
    KwTrue = 22,
    /// Keyword `false`.
    KwFalse = 23,
    /// Keyword `nil`.
    KwNil = 24,
    /// Operator `|>`.
    OpPipe = 25,
    /// Operator `=`.
    OpMatch = 26,
    /// Operator `==`.
    OpEq = 27,
    /// Operator `!=`.
    OpNeq = 28,
    /// Operator `===`.
    OpStrictEq = 29,
    /// Operator `!==`.
    OpStrictNeq = 30,
    /// Operator `=~`.
    OpRegexMatch = 31,
    /// Operator `<`.
    OpLt = 32,
    /// Operator `>`.
    OpGt = 33,
    /// Operator `<=`.
    OpLe = 34,
    /// Operator `>=`.
    OpGe = 35,
    /// Operator `&&`.
    OpAnd = 36,
    /// Operator `||`.
    OpOr = 37,
    /// Operator `&&&`.
    OpBitAnd = 38,
    /// Operator `|||`.
    OpBitOr = 39,
    /// Operator `^^^`.
    OpBitXor = 40,
    /// Operator `~~~`.
    OpBitNot = 41,
    /// Operator `and`.
    OpKwAnd = 42,
    /// Operator `or`.
    OpKwOr = 43,
    /// Operator `not`.
    OpKwNot = 44,
    /// Operator `!`.
    OpBang = 45,
    /// Operator `in`.
    OpIn = 46,
    /// Operator `not in`.
    OpNotIn = 47,
    /// Operator `+`.
    OpPlus = 48,
    /// Operator `-`.
    OpMinus = 49,
    /// Operator `*`.
    OpStar = 50,
    /// Operator `/`.
    OpSlash = 51,
    /// Operator `**`.
    OpPower = 52,
    /// Operator `++`.
    OpPlusPlus = 53,
    /// Operator `--`.
    OpMinusMinus = 54,
    /// Operator `+++`.
    OpPlus3 = 55,
    /// Operator `---`.
    OpMinus3 = 56,
    /// Operator `<>`.
    OpConcat = 57,
    /// Operator `..`.
    OpRange = 58,
    /// Operator `//`.
    OpStep = 59,
    /// Operator `<-`.
    OpLeftArrow = 60,
    /// Operator `->`.
    OpArrow = 61,
    /// Operator `=>`.
    OpFatArrow = 62,
    /// Operator `\\`.
    OpDefault = 63,
    /// Operator `when`.
    OpWhen = 64,
    /// Operator `::`.
    OpDoubleColon = 65,
    /// Operator `|`.
    OpBar = 66,
    /// Operator `&`.
    OpAmp = 67,
    /// Operator `@`.
    OpAt = 68,
    /// Operator `^`.
    OpCaret = 69,
    /// Operator `.`.
    OpDot = 70,
    /// Operator `<<<`.
    OpArrowL3 = 71,
    /// Operator `>>>`.
    OpArrowR3 = 72,
    /// Operator `<<~`.
    OpArrowLTilde = 73,
    /// Operator `~>>`.
    OpArrowRTilde = 74,
    /// Operator `<~`.
    OpLtTilde = 75,
    /// Operator `~>`.
    OpTildeGt = 76,
    /// Operator `<~>`.
    OpLtTildeGt = 77,
    /// Operator `<|>`.
    OpChoice = 78,
    /// Left parenthesis `(`.
    LParen = 79,
    /// Right parenthesis `)`.
    RParen = 80,
    /// Left bracket `[`.
    LBracket = 81,
    /// Right bracket `]`.
    RBracket = 82,
    /// Left brace `{`.
    LBrace = 83,
    /// Right brace `}`.
    RBrace = 84,
    /// Bitstring open `<<`.
    LBitstring = 85,
    /// Bitstring close `>>`.
    RBitstring = 86,
    /// Interpolation open `#{`.
    InterpStart = 87,
    /// Map prefix `%`.
    Percent = 88,
    /// Sigil prefix `~`.
    Tilde = 89,
    /// Comma `,`.
    Comma = 90,
    /// Semicolon `;`.
    Semicolon = 91,
    /// Colon `:`.
    Colon = 92,
    /// Double-quote delimiter `"` or `"""`.
    DoubleQuote = 93,
    /// Single-quote delimiter `'` or `'''`.
    SingleQuote = 94,
    /// Other unnamed punctuation or delimiter token.
    PunctLex = 95,
    /// Lexer or parser error sentinel token.
    ErrorLex = 96,
}

impl ElixirTokenKind {
    /// Total number of Elixir lexical token kinds.
    pub const COUNT: usize = 97_usize;

    /// Ordered table of all [`ElixirTokenKind`] variants indexed by discriminant (`0..97`).
    pub const ALL: [Self; Self::COUNT] = [
        Self::Comment,
        Self::IdentifierLex,
        Self::AliasLex,
        Self::AtomLex,
        Self::KeywordLex,
        Self::IntegerLex,
        Self::FloatLex,
        Self::CharLex,
        Self::BooleanLex,
        Self::NilLex,
        Self::OperatorIdentifierLex,
        Self::QuotedContentLex,
        Self::EscapeSequenceLex,
        Self::SigilNameLex,
        Self::SigilModifiersLex,
        Self::KwDo,
        Self::KwEnd,
        Self::KwFn,
        Self::KwAfter,
        Self::KwCatch,
        Self::KwElse,
        Self::KwRescue,
        Self::KwTrue,
        Self::KwFalse,
        Self::KwNil,
        Self::OpPipe,
        Self::OpMatch,
        Self::OpEq,
        Self::OpNeq,
        Self::OpStrictEq,
        Self::OpStrictNeq,
        Self::OpRegexMatch,
        Self::OpLt,
        Self::OpGt,
        Self::OpLe,
        Self::OpGe,
        Self::OpAnd,
        Self::OpOr,
        Self::OpBitAnd,
        Self::OpBitOr,
        Self::OpBitXor,
        Self::OpBitNot,
        Self::OpKwAnd,
        Self::OpKwOr,
        Self::OpKwNot,
        Self::OpBang,
        Self::OpIn,
        Self::OpNotIn,
        Self::OpPlus,
        Self::OpMinus,
        Self::OpStar,
        Self::OpSlash,
        Self::OpPower,
        Self::OpPlusPlus,
        Self::OpMinusMinus,
        Self::OpPlus3,
        Self::OpMinus3,
        Self::OpConcat,
        Self::OpRange,
        Self::OpStep,
        Self::OpLeftArrow,
        Self::OpArrow,
        Self::OpFatArrow,
        Self::OpDefault,
        Self::OpWhen,
        Self::OpDoubleColon,
        Self::OpBar,
        Self::OpAmp,
        Self::OpAt,
        Self::OpCaret,
        Self::OpDot,
        Self::OpArrowL3,
        Self::OpArrowR3,
        Self::OpArrowLTilde,
        Self::OpArrowRTilde,
        Self::OpLtTilde,
        Self::OpTildeGt,
        Self::OpLtTildeGt,
        Self::OpChoice,
        Self::LParen,
        Self::RParen,
        Self::LBracket,
        Self::RBracket,
        Self::LBrace,
        Self::RBrace,
        Self::LBitstring,
        Self::RBitstring,
        Self::InterpStart,
        Self::Percent,
        Self::Tilde,
        Self::Comma,
        Self::Semicolon,
        Self::Colon,
        Self::DoubleQuote,
        Self::SingleQuote,
        Self::PunctLex,
        Self::ErrorLex,
    ];

    /// Compact bit index (`0..97`) used inside [`ElixirTokenMask`].
    #[must_use = "returns the bit index of this Elixir token kind"]
    #[inline]
    pub const fn bit_index(self) -> ElixirTokenBitIndex {
        let raw = match self {
            Self::Comment => 0_u32,
            Self::IdentifierLex => 1_u32,
            Self::AliasLex => 2_u32,
            Self::AtomLex => 3_u32,
            Self::KeywordLex => 4_u32,
            Self::IntegerLex => 5_u32,
            Self::FloatLex => 6_u32,
            Self::CharLex => 7_u32,
            Self::BooleanLex => 8_u32,
            Self::NilLex => 9_u32,
            Self::OperatorIdentifierLex => 10_u32,
            Self::QuotedContentLex => 11_u32,
            Self::EscapeSequenceLex => 12_u32,
            Self::SigilNameLex => 13_u32,
            Self::SigilModifiersLex => 14_u32,
            Self::KwDo => 15_u32,
            Self::KwEnd => 16_u32,
            Self::KwFn => 17_u32,
            Self::KwAfter => 18_u32,
            Self::KwCatch => 19_u32,
            Self::KwElse => 20_u32,
            Self::KwRescue => 21_u32,
            Self::KwTrue => 22_u32,
            Self::KwFalse => 23_u32,
            Self::KwNil => 24_u32,
            Self::OpPipe => 25_u32,
            Self::OpMatch => 26_u32,
            Self::OpEq => 27_u32,
            Self::OpNeq => 28_u32,
            Self::OpStrictEq => 29_u32,
            Self::OpStrictNeq => 30_u32,
            Self::OpRegexMatch => 31_u32,
            Self::OpLt => 32_u32,
            Self::OpGt => 33_u32,
            Self::OpLe => 34_u32,
            Self::OpGe => 35_u32,
            Self::OpAnd => 36_u32,
            Self::OpOr => 37_u32,
            Self::OpBitAnd => 38_u32,
            Self::OpBitOr => 39_u32,
            Self::OpBitXor => 40_u32,
            Self::OpBitNot => 41_u32,
            Self::OpKwAnd => 42_u32,
            Self::OpKwOr => 43_u32,
            Self::OpKwNot => 44_u32,
            Self::OpBang => 45_u32,
            Self::OpIn => 46_u32,
            Self::OpNotIn => 47_u32,
            Self::OpPlus => 48_u32,
            Self::OpMinus => 49_u32,
            Self::OpStar => 50_u32,
            Self::OpSlash => 51_u32,
            Self::OpPower => 52_u32,
            Self::OpPlusPlus => 53_u32,
            Self::OpMinusMinus => 54_u32,
            Self::OpPlus3 => 55_u32,
            Self::OpMinus3 => 56_u32,
            Self::OpConcat => 57_u32,
            Self::OpRange => 58_u32,
            Self::OpStep => 59_u32,
            Self::OpLeftArrow => 60_u32,
            Self::OpArrow => 61_u32,
            Self::OpFatArrow => 62_u32,
            Self::OpDefault => 63_u32,
            Self::OpWhen => 64_u32,
            Self::OpDoubleColon => 65_u32,
            Self::OpBar => 66_u32,
            Self::OpAmp => 67_u32,
            Self::OpAt => 68_u32,
            Self::OpCaret => 69_u32,
            Self::OpDot => 70_u32,
            Self::OpArrowL3 => 71_u32,
            Self::OpArrowR3 => 72_u32,
            Self::OpArrowLTilde => 73_u32,
            Self::OpArrowRTilde => 74_u32,
            Self::OpLtTilde => 75_u32,
            Self::OpTildeGt => 76_u32,
            Self::OpLtTildeGt => 77_u32,
            Self::OpChoice => 78_u32,
            Self::LParen => 79_u32,
            Self::RParen => 80_u32,
            Self::LBracket => 81_u32,
            Self::RBracket => 82_u32,
            Self::LBrace => 83_u32,
            Self::RBrace => 84_u32,
            Self::LBitstring => 85_u32,
            Self::RBitstring => 86_u32,
            Self::InterpStart => 87_u32,
            Self::Percent => 88_u32,
            Self::Tilde => 89_u32,
            Self::Comma => 90_u32,
            Self::Semicolon => 91_u32,
            Self::Colon => 92_u32,
            Self::DoubleQuote => 93_u32,
            Self::SingleQuote => 94_u32,
            Self::PunctLex => 95_u32,
            Self::ErrorLex => 96_u32,
        };
        ElixirTokenBitIndex(raw)
    }
}

/// Compact 128-bit set of [`ElixirTokenKind`] values observed while lexing one source file.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ElixirTokenMask(u128);

impl ElixirTokenMask {
    /// Empty token mask containing zero token kinds.
    pub const EMPTY: Self = Self(0_u128);

    /// Insert `kind` into this mask in O(1).
    #[inline]
    pub const fn insert(&mut self, kind: ElixirTokenKind) {
        self.0 |= 1_u128 << kind.bit_index().0;
    }

    /// Test whether `kind` is present in this mask.
    #[must_use = "returns whether this token kind appeared in the source"]
    #[inline]
    pub const fn contains(self, kind: ElixirTokenKind) -> ElixirFlag {
        if (self.0 & (1_u128 << kind.bit_index().0)) != 0_u128 {
            ElixirFlag::Yes
        } else {
            ElixirFlag::No
        }
    }
}

impl From<ElixirTokenMask> for u128 {
    #[inline]
    fn from(mask: ElixirTokenMask) -> Self {
        mask.0
    }
}

/// Closed lookup result mapping an AST leaf, operator, or lexical token to [`ElixirTokenKind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElixirTokenLookup {
    /// Mapped vocabulary token kind.
    Present(ElixirTokenKind),
    /// No vocabulary token applies.
    Absent,
}

/// Copyable lexical summary returned in [`ryo_parser::ParsedTree::extra`] after parsing one Elixir file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElixirParseSummary {
    /// Exact bitset of Elixir lexical tokens observed while lexing this source file.
    pub tokens: ElixirTokenMask,
    /// Whether any whitespace trivia byte was skipped while lexing this source file.
    pub whitespace: ElixirWhitespacePresence,
    /// Leading UTF-8 BOM byte width (`0` or `3`).
    pub bom_len: SourceOffset,
}

const _: () = assert!(
    size_of::<ElixirTokenKind>() == 1_usize,
    "ElixirTokenKind must be 1 byte"
);
