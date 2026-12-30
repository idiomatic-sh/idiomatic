//! Compact 1-byte Elixir operator tags, token projections, and precedence classification.

use crate::constants::{
    ELIXIR_DELIM_DHEREDOC, ELIXIR_DELIM_DQUOTE, ELIXIR_DELIM_LBRACE, ELIXIR_DELIM_LBRACKET,
    ELIXIR_DELIM_LPAREN, ELIXIR_DELIM_RBRACE, ELIXIR_DELIM_RBRACKET, ELIXIR_DELIM_RPAREN,
    ELIXIR_DELIM_SHEREDOC, ELIXIR_DELIM_SQUOTE, ELIXIR_KW_AND, ELIXIR_KW_IN, ELIXIR_KW_NOT,
    ELIXIR_KW_OR, ELIXIR_KW_WHEN, ELIXIR_OP_AMP, ELIXIR_OP_AND, ELIXIR_OP_ARROW,
    ELIXIR_OP_ARROW_L_TILDE, ELIXIR_OP_ARROW_L3, ELIXIR_OP_ARROW_R_TILDE, ELIXIR_OP_ARROW_R3,
    ELIXIR_OP_AT, ELIXIR_OP_BANG, ELIXIR_OP_BAR, ELIXIR_OP_BIT_AND, ELIXIR_OP_BIT_NOT,
    ELIXIR_OP_BIT_OR, ELIXIR_OP_BIT_XOR, ELIXIR_OP_CARET, ELIXIR_OP_CHOICE, ELIXIR_OP_CONCAT,
    ELIXIR_OP_DEFAULT, ELIXIR_OP_DOT, ELIXIR_OP_DOUBLE_COLON, ELIXIR_OP_EQ, ELIXIR_OP_FAT_ARROW,
    ELIXIR_OP_GE, ELIXIR_OP_GT, ELIXIR_OP_LE, ELIXIR_OP_LEFT_ARROW, ELIXIR_OP_LT,
    ELIXIR_OP_LT_TILDE, ELIXIR_OP_LT_TILDE_GT, ELIXIR_OP_MATCH, ELIXIR_OP_MINUS,
    ELIXIR_OP_MINUS_MINUS, ELIXIR_OP_MINUS3, ELIXIR_OP_NEQ, ELIXIR_OP_NONE, ELIXIR_OP_NOT_IN,
    ELIXIR_OP_OR, ELIXIR_OP_PIPE, ELIXIR_OP_PLUS, ELIXIR_OP_PLUS_PLUS, ELIXIR_OP_PLUS3,
    ELIXIR_OP_POWER, ELIXIR_OP_RANGE, ELIXIR_OP_REGEX_MATCH, ELIXIR_OP_SLASH, ELIXIR_OP_STAR,
    ELIXIR_OP_STEP, ELIXIR_OP_STRICT_EQ, ELIXIR_OP_STRICT_NEQ, ELIXIR_OP_TILDE_GT,
    TOK_FLAG_FOLLOWED_BY_SPACE, TOK_FLAG_HEREDOC, TOK_FLAG_PRECEDED_BY_NEWLINE,
    TOK_FLAG_PRECEDED_BY_SPACE, TOK_FLAG_SINGLE_QUOTE,
};
use crate::schema::{BindingPower, ElixirLexFlags, ExSourceSlice, OpTokCount};
use crate::syntax::{ElixirFlag, ElixirNodeKind};
use crate::tokens::{ElixirLexKind, ElixirLexToken, ElixirTokenKind, ElixirTokenLookup};
use ryo_parser::ParserSource;

/// Canonical static source spelling of an [`ElixirOperator`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ElixirOperatorSpelling(&'static str);

impl From<ElixirOperatorSpelling> for &'static str {
    #[inline]
    fn from(spelling: ElixirOperatorSpelling) -> Self {
        spelling.0
    }
}

impl AsRef<str> for ElixirOperatorSpelling {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0
    }
}

/// Compact 1-byte Elixir operator tag stored 1-to-1 alongside flat preorder AST nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ElixirOperator {
    /// Node carries no operator token.
    None = 0,
    /// `|>`.
    Pipe = 1,
    /// `=`.
    Match = 2,
    /// `==`.
    Eq = 3,
    /// `!=`.
    Neq = 4,
    /// `===`.
    StrictEq = 5,
    /// `!==`.
    StrictNeq = 6,
    /// `=~`.
    RegexMatch = 7,
    /// `<`.
    Lt = 8,
    /// `>`.
    Gt = 9,
    /// `<=`.
    Le = 10,
    /// `>=`.
    Ge = 11,
    /// `&&`.
    And = 12,
    /// `||`.
    Or = 13,
    /// `&&&`.
    BitAnd = 14,
    /// `|||`.
    BitOr = 15,
    /// `^^^`.
    BitXor = 16,
    /// `~~~`.
    BitNot = 17,
    /// `and`.
    KwAnd = 18,
    /// `or`.
    KwOr = 19,
    /// `not`.
    KwNot = 20,
    /// `!`.
    Bang = 21,
    /// `in`.
    In = 22,
    /// `not in`.
    NotIn = 23,
    /// `+`.
    Plus = 24,
    /// `-`.
    Minus = 25,
    /// `*`.
    Star = 26,
    /// `/`.
    Slash = 27,
    /// `**`.
    Power = 28,
    /// `++`.
    PlusPlus = 29,
    /// `--`.
    MinusMinus = 30,
    /// `+++`.
    Plus3 = 31,
    /// `---`.
    Minus3 = 32,
    /// `<>`.
    Concat = 33,
    /// `..`.
    Range = 34,
    /// `//`.
    Step = 35,
    /// `<-`.
    LeftArrow = 36,
    /// `->`.
    Arrow = 37,
    /// `=>`.
    FatArrow = 38,
    /// `\\`.
    Default = 39,
    /// `when`.
    When = 40,
    /// `::`.
    DoubleColon = 41,
    /// `|`.
    Bar = 42,
    /// `&`.
    Amp = 43,
    /// `@`.
    At = 44,
    /// `^`.
    Caret = 45,
    /// `.`.
    Dot = 46,
    /// `<<<`.
    ArrowL3 = 47,
    /// `>>>`.
    ArrowR3 = 48,
    /// `<<~`.
    ArrowLTilde = 49,
    /// `~>>`.
    ArrowRTilde = 50,
    /// `<~`.
    LtTilde = 51,
    /// `~>`.
    TildeGt = 52,
    /// `<~>`.
    LtTildeGt = 53,
    /// `<|>`.
    Choice = 54,
}

impl ElixirOperator {
    /// Canonical Elixir source spelling of this operator, or `""` for [`Self::None`].
    #[must_use = "returns the canonical Elixir spelling of this operator"]
    #[inline]
    pub const fn spelling(self) -> ElixirOperatorSpelling {
        ElixirOperatorSpelling(match self {
            Self::None => ELIXIR_OP_NONE,
            Self::Pipe => ELIXIR_OP_PIPE,
            Self::Match => ELIXIR_OP_MATCH,
            Self::Eq => ELIXIR_OP_EQ,
            Self::Neq => ELIXIR_OP_NEQ,
            Self::StrictEq => ELIXIR_OP_STRICT_EQ,
            Self::StrictNeq => ELIXIR_OP_STRICT_NEQ,
            Self::RegexMatch => ELIXIR_OP_REGEX_MATCH,
            Self::Lt => ELIXIR_OP_LT,
            Self::Gt => ELIXIR_OP_GT,
            Self::Le => ELIXIR_OP_LE,
            Self::Ge => ELIXIR_OP_GE,
            Self::And => ELIXIR_OP_AND,
            Self::Or => ELIXIR_OP_OR,
            Self::BitAnd => ELIXIR_OP_BIT_AND,
            Self::BitOr => ELIXIR_OP_BIT_OR,
            Self::BitXor => ELIXIR_OP_BIT_XOR,
            Self::BitNot => ELIXIR_OP_BIT_NOT,
            Self::KwAnd => ELIXIR_KW_AND,
            Self::KwOr => ELIXIR_KW_OR,
            Self::KwNot => ELIXIR_KW_NOT,
            Self::Bang => ELIXIR_OP_BANG,
            Self::In => ELIXIR_KW_IN,
            Self::NotIn => ELIXIR_OP_NOT_IN,
            Self::Plus => ELIXIR_OP_PLUS,
            Self::Minus => ELIXIR_OP_MINUS,
            Self::Star => ELIXIR_OP_STAR,
            Self::Slash => ELIXIR_OP_SLASH,
            Self::Power => ELIXIR_OP_POWER,
            Self::PlusPlus => ELIXIR_OP_PLUS_PLUS,
            Self::MinusMinus => ELIXIR_OP_MINUS_MINUS,
            Self::Plus3 => ELIXIR_OP_PLUS3,
            Self::Minus3 => ELIXIR_OP_MINUS3,
            Self::Concat => ELIXIR_OP_CONCAT,
            Self::Range => ELIXIR_OP_RANGE,
            Self::Step => ELIXIR_OP_STEP,
            Self::LeftArrow => ELIXIR_OP_LEFT_ARROW,
            Self::Arrow => ELIXIR_OP_ARROW,
            Self::FatArrow => ELIXIR_OP_FAT_ARROW,
            Self::Default => ELIXIR_OP_DEFAULT,
            Self::When => ELIXIR_KW_WHEN,
            Self::DoubleColon => ELIXIR_OP_DOUBLE_COLON,
            Self::Bar => ELIXIR_OP_BAR,
            Self::Amp => ELIXIR_OP_AMP,
            Self::At => ELIXIR_OP_AT,
            Self::Caret => ELIXIR_OP_CARET,
            Self::Dot => ELIXIR_OP_DOT,
            Self::ArrowL3 => ELIXIR_OP_ARROW_L3,
            Self::ArrowR3 => ELIXIR_OP_ARROW_R3,
            Self::ArrowLTilde => ELIXIR_OP_ARROW_L_TILDE,
            Self::ArrowRTilde => ELIXIR_OP_ARROW_R_TILDE,
            Self::LtTilde => ELIXIR_OP_LT_TILDE,
            Self::TildeGt => ELIXIR_OP_TILDE_GT,
            Self::LtTildeGt => ELIXIR_OP_LT_TILDE_GT,
            Self::Choice => ELIXIR_OP_CHOICE,
        })
    }

    /// Map this operator tag to its [`ElixirTokenLookup`].
    #[must_use = "returns the vocabulary token kind for this operator"]
    #[inline]
    pub const fn token_kind(self) -> ElixirTokenLookup {
        match self {
            Self::None => ElixirTokenLookup::Absent,
            Self::Pipe => ElixirTokenLookup::Present(ElixirTokenKind::OpPipe),
            Self::Match => ElixirTokenLookup::Present(ElixirTokenKind::OpMatch),
            Self::Eq => ElixirTokenLookup::Present(ElixirTokenKind::OpEq),
            Self::Neq => ElixirTokenLookup::Present(ElixirTokenKind::OpNeq),
            Self::StrictEq => ElixirTokenLookup::Present(ElixirTokenKind::OpStrictEq),
            Self::StrictNeq => ElixirTokenLookup::Present(ElixirTokenKind::OpStrictNeq),
            Self::RegexMatch => ElixirTokenLookup::Present(ElixirTokenKind::OpRegexMatch),
            Self::Lt => ElixirTokenLookup::Present(ElixirTokenKind::OpLt),
            Self::Gt => ElixirTokenLookup::Present(ElixirTokenKind::OpGt),
            Self::Le => ElixirTokenLookup::Present(ElixirTokenKind::OpLe),
            Self::Ge => ElixirTokenLookup::Present(ElixirTokenKind::OpGe),
            Self::And => ElixirTokenLookup::Present(ElixirTokenKind::OpAnd),
            Self::Or => ElixirTokenLookup::Present(ElixirTokenKind::OpOr),
            Self::BitAnd => ElixirTokenLookup::Present(ElixirTokenKind::OpBitAnd),
            Self::BitOr => ElixirTokenLookup::Present(ElixirTokenKind::OpBitOr),
            Self::BitXor => ElixirTokenLookup::Present(ElixirTokenKind::OpBitXor),
            Self::BitNot => ElixirTokenLookup::Present(ElixirTokenKind::OpBitNot),
            Self::KwAnd => ElixirTokenLookup::Present(ElixirTokenKind::OpKwAnd),
            Self::KwOr => ElixirTokenLookup::Present(ElixirTokenKind::OpKwOr),
            Self::KwNot => ElixirTokenLookup::Present(ElixirTokenKind::OpKwNot),
            Self::Bang => ElixirTokenLookup::Present(ElixirTokenKind::OpBang),
            Self::In => ElixirTokenLookup::Present(ElixirTokenKind::OpIn),
            Self::NotIn => ElixirTokenLookup::Present(ElixirTokenKind::OpNotIn),
            Self::Plus => ElixirTokenLookup::Present(ElixirTokenKind::OpPlus),
            Self::Minus => ElixirTokenLookup::Present(ElixirTokenKind::OpMinus),
            Self::Star => ElixirTokenLookup::Present(ElixirTokenKind::OpStar),
            Self::Slash => ElixirTokenLookup::Present(ElixirTokenKind::OpSlash),
            Self::Power => ElixirTokenLookup::Present(ElixirTokenKind::OpPower),
            Self::PlusPlus => ElixirTokenLookup::Present(ElixirTokenKind::OpPlusPlus),
            Self::MinusMinus => ElixirTokenLookup::Present(ElixirTokenKind::OpMinusMinus),
            Self::Plus3 => ElixirTokenLookup::Present(ElixirTokenKind::OpPlus3),
            Self::Minus3 => ElixirTokenLookup::Present(ElixirTokenKind::OpMinus3),
            Self::Concat => ElixirTokenLookup::Present(ElixirTokenKind::OpConcat),
            Self::Range => ElixirTokenLookup::Present(ElixirTokenKind::OpRange),
            Self::Step => ElixirTokenLookup::Present(ElixirTokenKind::OpStep),
            Self::LeftArrow => ElixirTokenLookup::Present(ElixirTokenKind::OpLeftArrow),
            Self::Arrow => ElixirTokenLookup::Present(ElixirTokenKind::OpArrow),
            Self::FatArrow => ElixirTokenLookup::Present(ElixirTokenKind::OpFatArrow),
            Self::Default => ElixirTokenLookup::Present(ElixirTokenKind::OpDefault),
            Self::When => ElixirTokenLookup::Present(ElixirTokenKind::OpWhen),
            Self::DoubleColon => ElixirTokenLookup::Present(ElixirTokenKind::OpDoubleColon),
            Self::Bar => ElixirTokenLookup::Present(ElixirTokenKind::OpBar),
            Self::Amp => ElixirTokenLookup::Present(ElixirTokenKind::OpAmp),
            Self::At => ElixirTokenLookup::Present(ElixirTokenKind::OpAt),
            Self::Caret => ElixirTokenLookup::Present(ElixirTokenKind::OpCaret),
            Self::Dot => ElixirTokenLookup::Present(ElixirTokenKind::OpDot),
            Self::ArrowL3 => ElixirTokenLookup::Present(ElixirTokenKind::OpArrowL3),
            Self::ArrowR3 => ElixirTokenLookup::Present(ElixirTokenKind::OpArrowR3),
            Self::ArrowLTilde => ElixirTokenLookup::Present(ElixirTokenKind::OpArrowLTilde),
            Self::ArrowRTilde => ElixirTokenLookup::Present(ElixirTokenKind::OpArrowRTilde),
            Self::LtTilde => ElixirTokenLookup::Present(ElixirTokenKind::OpLtTilde),
            Self::TildeGt => ElixirTokenLookup::Present(ElixirTokenKind::OpTildeGt),
            Self::LtTildeGt => ElixirTokenLookup::Present(ElixirTokenKind::OpLtTildeGt),
            Self::Choice => ElixirTokenLookup::Present(ElixirTokenKind::OpChoice),
        }
    }
}

/// Map a leaf [`ElixirNodeKind`] to its direct lexical [`ElixirTokenKind`].
#[must_use = "returns the lexical token kind for a leaf AST node"]
#[inline]
pub const fn leaf_token_for_node(node: ElixirNodeKind) -> ElixirTokenLookup {
    match node {
        ElixirNodeKind::Identifier => ElixirTokenLookup::Present(ElixirTokenKind::IdentifierLex),
        ElixirNodeKind::Alias => ElixirTokenLookup::Present(ElixirTokenKind::AliasLex),
        ElixirNodeKind::Atom => ElixirTokenLookup::Present(ElixirTokenKind::AtomLex),
        ElixirNodeKind::Keyword => ElixirTokenLookup::Present(ElixirTokenKind::KeywordLex),
        ElixirNodeKind::Integer => ElixirTokenLookup::Present(ElixirTokenKind::IntegerLex),
        ElixirNodeKind::Float => ElixirTokenLookup::Present(ElixirTokenKind::FloatLex),
        ElixirNodeKind::Char => ElixirTokenLookup::Present(ElixirTokenKind::CharLex),
        ElixirNodeKind::Boolean => ElixirTokenLookup::Present(ElixirTokenKind::BooleanLex),
        ElixirNodeKind::Nil => ElixirTokenLookup::Present(ElixirTokenKind::NilLex),
        ElixirNodeKind::OperatorIdentifier => {
            ElixirTokenLookup::Present(ElixirTokenKind::OperatorIdentifierLex)
        }
        ElixirNodeKind::QuotedContent => {
            ElixirTokenLookup::Present(ElixirTokenKind::QuotedContentLex)
        }
        ElixirNodeKind::EscapeSequence => {
            ElixirTokenLookup::Present(ElixirTokenKind::EscapeSequenceLex)
        }
        ElixirNodeKind::SigilName => ElixirTokenLookup::Present(ElixirTokenKind::SigilNameLex),
        ElixirNodeKind::SigilModifiers => {
            ElixirTokenLookup::Present(ElixirTokenKind::SigilModifiersLex)
        }
        ElixirNodeKind::Source
        | ElixirNodeKind::AccessCall
        | ElixirNodeKind::AfterBlock
        | ElixirNodeKind::AnonymousFunction
        | ElixirNodeKind::Arguments
        | ElixirNodeKind::BinaryOperator
        | ElixirNodeKind::Bitstring
        | ElixirNodeKind::Block
        | ElixirNodeKind::Body
        | ElixirNodeKind::Call
        | ElixirNodeKind::CatchBlock
        | ElixirNodeKind::Charlist
        | ElixirNodeKind::DoBlock
        | ElixirNodeKind::Dot
        | ElixirNodeKind::ElseBlock
        | ElixirNodeKind::Interpolation
        | ElixirNodeKind::Keywords
        | ElixirNodeKind::List
        | ElixirNodeKind::Map
        | ElixirNodeKind::MapContent
        | ElixirNodeKind::Pair
        | ElixirNodeKind::QuotedAtom
        | ElixirNodeKind::QuotedKeyword
        | ElixirNodeKind::RescueBlock
        | ElixirNodeKind::Sigil
        | ElixirNodeKind::StabClause
        | ElixirNodeKind::String
        | ElixirNodeKind::Struct
        | ElixirNodeKind::Tuple
        | ElixirNodeKind::UnaryOperator => ElixirTokenLookup::Absent,
    }
}

/// Map a lexical token to its direct unnamed/punctuation [`ElixirTokenKind`].
#[must_use = "returns the vocabulary token kind for an unnamed lexical token"]
#[inline]
pub fn lex_to_token(tok: ElixirLexToken, source: ParserSource<'_>) -> ElixirTokenLookup {
    let op = op_of_lex_kind(tok.kind);
    if op != ElixirOperator::None {
        return op.token_kind();
    }
    if matches!(
        tok.kind,
        ElixirLexKind::SigilOpen | ElixirLexKind::QuotedEnd
    ) {
        return delim_token_for_slice(tok, ExSourceSlice(source.as_ref()));
    }
    non_op_lex_to_token(tok.kind)
}

/// Map a non-operator, non-quoted-delimiter [`ElixirLexKind`] to its direct [`ElixirTokenKind`].
#[inline]
fn non_op_lex_to_token(kind: ElixirLexKind) -> ElixirTokenLookup {
    const MAP: [(ElixirLexKind, ElixirTokenKind); 28] = [
        (ElixirLexKind::KwDo, ElixirTokenKind::KwDo),
        (ElixirLexKind::KwEnd, ElixirTokenKind::KwEnd),
        (ElixirLexKind::KwFn, ElixirTokenKind::KwFn),
        (ElixirLexKind::KwAfter, ElixirTokenKind::KwAfter),
        (ElixirLexKind::KwCatch, ElixirTokenKind::KwCatch),
        (ElixirLexKind::KwElse, ElixirTokenKind::KwElse),
        (ElixirLexKind::KwRescue, ElixirTokenKind::KwRescue),
        (ElixirLexKind::KwTrue, ElixirTokenKind::KwTrue),
        (ElixirLexKind::KwFalse, ElixirTokenKind::KwFalse),
        (ElixirLexKind::KwNil, ElixirTokenKind::KwNil),
        (ElixirLexKind::LParen, ElixirTokenKind::LParen),
        (ElixirLexKind::RParen, ElixirTokenKind::RParen),
        (ElixirLexKind::LBracket, ElixirTokenKind::LBracket),
        (ElixirLexKind::RBracket, ElixirTokenKind::RBracket),
        (ElixirLexKind::LBrace, ElixirTokenKind::LBrace),
        (ElixirLexKind::RBrace, ElixirTokenKind::RBrace),
        (ElixirLexKind::InterpEnd, ElixirTokenKind::RBrace),
        (ElixirLexKind::LBitstring, ElixirTokenKind::LBitstring),
        (ElixirLexKind::RBitstring, ElixirTokenKind::RBitstring),
        (ElixirLexKind::Percent, ElixirTokenKind::Percent),
        (ElixirLexKind::Comma, ElixirTokenKind::Comma),
        (ElixirLexKind::Semicolon, ElixirTokenKind::Semicolon),
        (ElixirLexKind::Colon, ElixirTokenKind::Colon),
        (ElixirLexKind::QuotedAtomColon, ElixirTokenKind::Colon),
        (ElixirLexKind::SigilTilde, ElixirTokenKind::Tilde),
        (ElixirLexKind::InterpStart, ElixirTokenKind::InterpStart),
        (ElixirLexKind::StringStart, ElixirTokenKind::DoubleQuote),
        (ElixirLexKind::CharlistStart, ElixirTokenKind::SingleQuote),
    ];
    for &(lex_k, tok_k) in &MAP {
        if lex_k == kind {
            return ElixirTokenLookup::Present(tok_k);
        }
    }
    ElixirTokenLookup::Absent
}

/// Map a sigil or quoted delimiter token (`SigilOpen` / `QuotedEnd`) to its [`ElixirTokenKind`].
fn delim_token_for_slice(tok: ElixirLexToken, source: ExSourceSlice<'_>) -> ElixirTokenLookup {
    const DELIMS: [(&str, ElixirTokenKind); 14] = [
        (ELIXIR_DELIM_DQUOTE, ElixirTokenKind::DoubleQuote),
        (ELIXIR_DELIM_DHEREDOC, ElixirTokenKind::DoubleQuote),
        (ELIXIR_DELIM_SQUOTE, ElixirTokenKind::SingleQuote),
        (ELIXIR_DELIM_SHEREDOC, ElixirTokenKind::SingleQuote),
        (ELIXIR_OP_SLASH, ElixirTokenKind::OpSlash),
        (ELIXIR_OP_BAR, ElixirTokenKind::OpBar),
        (ELIXIR_DELIM_LPAREN, ElixirTokenKind::LParen),
        (ELIXIR_DELIM_RPAREN, ElixirTokenKind::RParen),
        (ELIXIR_DELIM_LBRACKET, ElixirTokenKind::LBracket),
        (ELIXIR_DELIM_RBRACKET, ElixirTokenKind::RBracket),
        (ELIXIR_DELIM_LBRACE, ElixirTokenKind::LBrace),
        (ELIXIR_DELIM_RBRACE, ElixirTokenKind::RBrace),
        (ELIXIR_OP_LT, ElixirTokenKind::OpLt),
        (ELIXIR_OP_GT, ElixirTokenKind::OpGt),
    ];
    if tok.flags.has_any(ElixirLexFlags(TOK_FLAG_HEREDOC)) == ElixirFlag::Yes {
        if tok.flags.has_any(ElixirLexFlags(TOK_FLAG_SINGLE_QUOTE)) == ElixirFlag::Yes {
            return ElixirTokenLookup::Present(ElixirTokenKind::SingleQuote);
        }
        return ElixirTokenLookup::Present(ElixirTokenKind::DoubleQuote);
    }
    let (Ok(start), Ok(end)) = (
        ryo_parser::offset_to_usize(tok.start),
        ryo_parser::offset_to_usize(tok.end),
    ) else {
        return ElixirTokenLookup::Absent;
    };
    let Some(slice) = source.0.get(start..end) else {
        return ElixirTokenLookup::Absent;
    };
    for &(pat, tok_kind) in &DELIMS {
        if slice == pat {
            return ElixirTokenLookup::Present(tok_kind);
        }
    }
    ElixirTokenLookup::Absent
}

/// Map an [`ElixirLexKind`] operator token to its [`ElixirOperator`].
#[inline]
pub(crate) const fn op_of_lex_kind(kind: ElixirLexKind) -> ElixirOperator {
    match kind {
        ElixirLexKind::OpPipe => ElixirOperator::Pipe,
        ElixirLexKind::OpMatch => ElixirOperator::Match,
        ElixirLexKind::OpEq => ElixirOperator::Eq,
        ElixirLexKind::OpNeq => ElixirOperator::Neq,
        ElixirLexKind::OpStrictEq => ElixirOperator::StrictEq,
        ElixirLexKind::OpStrictNeq => ElixirOperator::StrictNeq,
        ElixirLexKind::OpRegexMatch => ElixirOperator::RegexMatch,
        ElixirLexKind::OpLt => ElixirOperator::Lt,
        ElixirLexKind::OpGt => ElixirOperator::Gt,
        ElixirLexKind::OpLe => ElixirOperator::Le,
        ElixirLexKind::OpGe => ElixirOperator::Ge,
        ElixirLexKind::OpAnd => ElixirOperator::And,
        ElixirLexKind::OpOr => ElixirOperator::Or,
        ElixirLexKind::OpBitAnd => ElixirOperator::BitAnd,
        ElixirLexKind::OpBitOr => ElixirOperator::BitOr,
        ElixirLexKind::OpBitXor => ElixirOperator::BitXor,
        ElixirLexKind::OpBitNot => ElixirOperator::BitNot,
        ElixirLexKind::OpKwAnd => ElixirOperator::KwAnd,
        ElixirLexKind::OpKwOr => ElixirOperator::KwOr,
        ElixirLexKind::OpKwNot => ElixirOperator::KwNot,
        ElixirLexKind::OpBang => ElixirOperator::Bang,
        ElixirLexKind::OpIn => ElixirOperator::In,
        ElixirLexKind::OpPlus => ElixirOperator::Plus,
        ElixirLexKind::OpMinus => ElixirOperator::Minus,
        ElixirLexKind::OpStar => ElixirOperator::Star,
        ElixirLexKind::OpSlash => ElixirOperator::Slash,
        ElixirLexKind::OpPower => ElixirOperator::Power,
        ElixirLexKind::OpPlusPlus => ElixirOperator::PlusPlus,
        ElixirLexKind::OpMinusMinus => ElixirOperator::MinusMinus,
        ElixirLexKind::OpPlus3 => ElixirOperator::Plus3,
        ElixirLexKind::OpMinus3 => ElixirOperator::Minus3,
        ElixirLexKind::OpConcat => ElixirOperator::Concat,
        ElixirLexKind::OpRange => ElixirOperator::Range,
        ElixirLexKind::OpStep => ElixirOperator::Step,
        ElixirLexKind::OpLeftArrow => ElixirOperator::LeftArrow,
        ElixirLexKind::OpArrow => ElixirOperator::Arrow,
        ElixirLexKind::OpFatArrow => ElixirOperator::FatArrow,
        ElixirLexKind::OpDefault => ElixirOperator::Default,
        ElixirLexKind::OpWhen => ElixirOperator::When,
        ElixirLexKind::OpDoubleColon => ElixirOperator::DoubleColon,
        ElixirLexKind::OpBar => ElixirOperator::Bar,
        ElixirLexKind::OpAmp => ElixirOperator::Amp,
        ElixirLexKind::OpAt => ElixirOperator::At,
        ElixirLexKind::OpCaret => ElixirOperator::Caret,
        ElixirLexKind::OpDot => ElixirOperator::Dot,
        ElixirLexKind::OpArrowL3 => ElixirOperator::ArrowL3,
        ElixirLexKind::OpArrowR3 => ElixirOperator::ArrowR3,
        ElixirLexKind::OpArrowLTilde => ElixirOperator::ArrowLTilde,
        ElixirLexKind::OpArrowRTilde => ElixirOperator::ArrowRTilde,
        ElixirLexKind::OpLtTilde => ElixirOperator::LtTilde,
        ElixirLexKind::OpTildeGt => ElixirOperator::TildeGt,
        ElixirLexKind::OpLtTildeGt => ElixirOperator::LtTildeGt,
        ElixirLexKind::OpChoice => ElixirOperator::Choice,
        ElixirLexKind::Eof
        | ElixirLexKind::Ident
        | ElixirLexKind::Alias
        | ElixirLexKind::Atom
        | ElixirLexKind::Keyword
        | ElixirLexKind::Integer
        | ElixirLexKind::Float
        | ElixirLexKind::Char
        | ElixirLexKind::Ellipsis
        | ElixirLexKind::KwDo
        | ElixirLexKind::KwEnd
        | ElixirLexKind::KwFn
        | ElixirLexKind::KwAfter
        | ElixirLexKind::KwCatch
        | ElixirLexKind::KwElse
        | ElixirLexKind::KwRescue
        | ElixirLexKind::KwTrue
        | ElixirLexKind::KwFalse
        | ElixirLexKind::KwNil
        | ElixirLexKind::LParen
        | ElixirLexKind::RParen
        | ElixirLexKind::LBracket
        | ElixirLexKind::RBracket
        | ElixirLexKind::LBrace
        | ElixirLexKind::RBrace
        | ElixirLexKind::LBitstring
        | ElixirLexKind::RBitstring
        | ElixirLexKind::Percent
        | ElixirLexKind::Comma
        | ElixirLexKind::Semicolon
        | ElixirLexKind::Colon
        | ElixirLexKind::StringStart
        | ElixirLexKind::CharlistStart
        | ElixirLexKind::QuotedAtomColon
        | ElixirLexKind::SigilTilde
        | ElixirLexKind::SigilName
        | ElixirLexKind::SigilOpen
        | ElixirLexKind::QuotedContent
        | ElixirLexKind::EscapeSequence
        | ElixirLexKind::InterpStart
        | ElixirLexKind::InterpEnd
        | ElixirLexKind::QuotedEnd
        | ElixirLexKind::SigilModifiers => ElixirOperator::None,
    }
}

/// Postfix `.` / `(...)` / `[...]` / `@` tight operand binding power.
pub(crate) const BP_DOT: BindingPower = BindingPower(80_u8);

/// Binary operator binding power and operator tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ElixirInfixOp {
    /// Left binding power.
    pub(crate) left_bp: BindingPower,
    /// Right binding power.
    pub(crate) right_bp: BindingPower,
    /// Operator tag recorded on the `BinaryOperator` node.
    pub(crate) op: ElixirOperator,
    /// Number of lexical tokens consumed (`2` for `not in`, `1` for all others).
    pub(crate) tok_count: OpTokCount,
}

/// Closed infix operator classification without bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElixirInfixLookup {
    /// Current token(s) form a binary operator.
    Op(ElixirInfixOp),
    /// Current token does not continue as a binary operator.
    None,
}

/// Closed infix binding-power lookup without bare `Option`.
#[derive(Clone, Copy)]
enum ElixirBpPair {
    /// Left and right binding powers for a single-token binary operator.
    Pair(BindingPower, BindingPower),
    /// Token is not a single-token binary operator.
    None,
}

/// Classify `cur` (and `next` for `not in`) as an Elixir binary infix operator.
pub(crate) fn classify_infix(cur: ElixirLexToken, next: ElixirLexToken) -> ElixirInfixLookup {
    if cur
        .flags
        .has_any(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_NEWLINE))
        == ElixirFlag::Yes
        && matches!(cur.kind, ElixirLexKind::OpPlus | ElixirLexKind::OpMinus)
        && cur
            .flags
            .has_any(ElixirLexFlags(TOK_FLAG_FOLLOWED_BY_SPACE))
            == ElixirFlag::No
    {
        return ElixirInfixLookup::None;
    }
    if cur.kind == ElixirLexKind::OpKwNot && next.kind == ElixirLexKind::OpIn {
        return ElixirInfixLookup::Op(ElixirInfixOp {
            left_bp: BindingPower(52_u8),
            right_bp: BindingPower(53_u8),
            op: ElixirOperator::NotIn,
            tok_count: OpTokCount(2_u8),
        });
    }
    let op = op_of_lex_kind(cur.kind);
    let ElixirBpPair::Pair(left_bp, right_bp) = infix_binding_power(op) else {
        return ElixirInfixLookup::None;
    };
    ElixirInfixLookup::Op(ElixirInfixOp {
        left_bp,
        right_bp,
        op,
        tok_count: OpTokCount(1_u8),
    })
}

/// Lookup `(left_bp, right_bp)` for single-token Elixir binary operators.
const fn infix_binding_power(op: ElixirOperator) -> ElixirBpPair {
    match op {
        ElixirOperator::LeftArrow | ElixirOperator::Default => {
            ElixirBpPair::Pair(BindingPower(10_u8), BindingPower(11_u8))
        }
        ElixirOperator::When => ElixirBpPair::Pair(BindingPower(14_u8), BindingPower(13_u8)),
        ElixirOperator::DoubleColon => ElixirBpPair::Pair(BindingPower(18_u8), BindingPower(17_u8)),
        ElixirOperator::Bar => ElixirBpPair::Pair(BindingPower(22_u8), BindingPower(21_u8)),
        ElixirOperator::FatArrow => ElixirBpPair::Pair(BindingPower(24_u8), BindingPower(23_u8)),
        ElixirOperator::Match => ElixirBpPair::Pair(BindingPower(28_u8), BindingPower(27_u8)),
        ElixirOperator::Or | ElixirOperator::BitOr | ElixirOperator::KwOr => {
            ElixirBpPair::Pair(BindingPower(32_u8), BindingPower(33_u8))
        }
        ElixirOperator::And | ElixirOperator::BitAnd | ElixirOperator::KwAnd => {
            ElixirBpPair::Pair(BindingPower(36_u8), BindingPower(37_u8))
        }
        ElixirOperator::Eq
        | ElixirOperator::Neq
        | ElixirOperator::RegexMatch
        | ElixirOperator::StrictEq
        | ElixirOperator::StrictNeq => ElixirBpPair::Pair(BindingPower(40_u8), BindingPower(41_u8)),
        ElixirOperator::Lt | ElixirOperator::Gt | ElixirOperator::Le | ElixirOperator::Ge => {
            ElixirBpPair::Pair(BindingPower(44_u8), BindingPower(45_u8))
        }
        ElixirOperator::Pipe
        | ElixirOperator::ArrowL3
        | ElixirOperator::ArrowR3
        | ElixirOperator::ArrowLTilde
        | ElixirOperator::ArrowRTilde
        | ElixirOperator::LtTilde
        | ElixirOperator::TildeGt
        | ElixirOperator::LtTildeGt
        | ElixirOperator::Choice => ElixirBpPair::Pair(BindingPower(48_u8), BindingPower(49_u8)),
        ElixirOperator::In | ElixirOperator::NotIn => {
            ElixirBpPair::Pair(BindingPower(52_u8), BindingPower(53_u8))
        }
        ElixirOperator::BitXor => ElixirBpPair::Pair(BindingPower(56_u8), BindingPower(57_u8)),
        ElixirOperator::Step => ElixirBpPair::Pair(BindingPower(58_u8), BindingPower(57_u8)),
        ElixirOperator::Range
        | ElixirOperator::PlusPlus
        | ElixirOperator::MinusMinus
        | ElixirOperator::Plus3
        | ElixirOperator::Minus3
        | ElixirOperator::Concat => ElixirBpPair::Pair(BindingPower(60_u8), BindingPower(59_u8)),
        ElixirOperator::Plus | ElixirOperator::Minus => {
            ElixirBpPair::Pair(BindingPower(64_u8), BindingPower(65_u8))
        }
        ElixirOperator::Star | ElixirOperator::Slash => {
            ElixirBpPair::Pair(BindingPower(68_u8), BindingPower(69_u8))
        }
        ElixirOperator::Power => ElixirBpPair::Pair(BindingPower(76_u8), BindingPower(77_u8)),
        ElixirOperator::None
        | ElixirOperator::BitNot
        | ElixirOperator::KwNot
        | ElixirOperator::Bang
        | ElixirOperator::Arrow
        | ElixirOperator::Amp
        | ElixirOperator::At
        | ElixirOperator::Caret
        | ElixirOperator::Dot => ElixirBpPair::None,
    }
}

/// Whether `tok` can begin a parenless call argument after an identifier or remote dot call.
pub(crate) fn can_start_parenless_arg(tok: ElixirLexToken, next: ElixirLexToken) -> ElixirFlag {
    if tok
        .flags
        .has_any(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_NEWLINE))
        == ElixirFlag::Yes
    {
        return ElixirFlag::No;
    }
    if matches!(tok.kind, ElixirLexKind::OpPlus | ElixirLexKind::OpMinus) {
        if tok
            .flags
            .has_any(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_SPACE))
            == ElixirFlag::Yes
            && tok
                .flags
                .has_any(ElixirLexFlags(TOK_FLAG_FOLLOWED_BY_SPACE))
                == ElixirFlag::No
        {
            return ElixirFlag::Yes;
        }
        return ElixirFlag::No;
    }
    if tok.kind == ElixirLexKind::OpKwNot && next.kind == ElixirLexKind::OpIn {
        return ElixirFlag::No;
    }
    if matches!(
        tok.kind,
        ElixirLexKind::Ident
            | ElixirLexKind::Alias
            | ElixirLexKind::Atom
            | ElixirLexKind::Keyword
            | ElixirLexKind::Integer
            | ElixirLexKind::Float
            | ElixirLexKind::Char
            | ElixirLexKind::Ellipsis
            | ElixirLexKind::KwFn
            | ElixirLexKind::KwTrue
            | ElixirLexKind::KwFalse
            | ElixirLexKind::KwNil
            | ElixirLexKind::OpBang
            | ElixirLexKind::OpKwNot
            | ElixirLexKind::OpCaret
            | ElixirLexKind::OpBitNot
            | ElixirLexKind::OpAt
            | ElixirLexKind::OpAmp
            | ElixirLexKind::LParen
            | ElixirLexKind::LBracket
            | ElixirLexKind::LBrace
            | ElixirLexKind::LBitstring
            | ElixirLexKind::Percent
            | ElixirLexKind::StringStart
            | ElixirLexKind::CharlistStart
            | ElixirLexKind::QuotedAtomColon
            | ElixirLexKind::SigilTilde
    ) {
        ElixirFlag::Yes
    } else {
        ElixirFlag::No
    }
}

/// Whether `kind` is an operator that can appear as an `operator_identifier` after `.` or `&`.
pub(crate) const fn is_operator_ident_kind(kind: ElixirLexKind) -> ElixirFlag {
    let op = op_of_lex_kind(kind);
    if matches!(op, ElixirOperator::None | ElixirOperator::Dot) {
        ElixirFlag::No
    } else {
        ElixirFlag::Yes
    }
}

const _: () = assert!(
    size_of::<ElixirOperator>() == 1_usize,
    "ElixirOperator must be 1 byte"
);
