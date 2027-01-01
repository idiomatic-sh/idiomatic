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
use crate::schema::{BindingPower, ExSourceSlice, LexFlags, OpTokCount};
use crate::syntax::{LexFlag, NodeKind};
use crate::tokens::{LexKind, LexToken, Lookup, Token};
use ryo_parser::tree::types::ParserSource;

/// Canonical static source spelling of an [`Operator`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Spelling(&'static str);

impl From<Spelling> for &'static str {
    #[inline]
    fn from(spelling: Spelling) -> Self {
        spelling.0
    }
}

impl AsRef<str> for Spelling {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0
    }
}

/// Compact 1-byte Elixir operator tag stored 1-to-1 alongside flat preorder AST nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Operator {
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

impl Operator {
    /// Canonical Elixir source spelling of this operator, or `""` for [`Self::None`].
    #[must_use = "returns the canonical Elixir spelling of this operator"]
    #[inline]
    pub const fn spelling(self) -> Spelling {
        Spelling(match self {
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

    /// Map this operator tag to its [`Lookup`].
    #[must_use = "returns the vocabulary token kind for this operator"]
    #[inline]
    pub const fn token_kind(self) -> Lookup {
        match self {
            Self::None => Lookup::Absent,
            Self::Pipe => Lookup::Present(Token::OpPipe),
            Self::Match => Lookup::Present(Token::OpMatch),
            Self::Eq => Lookup::Present(Token::OpEq),
            Self::Neq => Lookup::Present(Token::OpNeq),
            Self::StrictEq => Lookup::Present(Token::OpStrictEq),
            Self::StrictNeq => Lookup::Present(Token::OpStrictNeq),
            Self::RegexMatch => Lookup::Present(Token::OpRegexMatch),
            Self::Lt => Lookup::Present(Token::OpLt),
            Self::Gt => Lookup::Present(Token::OpGt),
            Self::Le => Lookup::Present(Token::OpLe),
            Self::Ge => Lookup::Present(Token::OpGe),
            Self::And => Lookup::Present(Token::OpAnd),
            Self::Or => Lookup::Present(Token::OpOr),
            Self::BitAnd => Lookup::Present(Token::OpBitAnd),
            Self::BitOr => Lookup::Present(Token::OpBitOr),
            Self::BitXor => Lookup::Present(Token::OpBitXor),
            Self::BitNot => Lookup::Present(Token::OpBitNot),
            Self::KwAnd => Lookup::Present(Token::OpKwAnd),
            Self::KwOr => Lookup::Present(Token::OpKwOr),
            Self::KwNot => Lookup::Present(Token::OpKwNot),
            Self::Bang => Lookup::Present(Token::OpBang),
            Self::In => Lookup::Present(Token::OpIn),
            Self::NotIn => Lookup::Present(Token::OpNotIn),
            Self::Plus => Lookup::Present(Token::OpPlus),
            Self::Minus => Lookup::Present(Token::OpMinus),
            Self::Star => Lookup::Present(Token::OpStar),
            Self::Slash => Lookup::Present(Token::OpSlash),
            Self::Power => Lookup::Present(Token::OpPower),
            Self::PlusPlus => Lookup::Present(Token::OpPlusPlus),
            Self::MinusMinus => Lookup::Present(Token::OpMinusMinus),
            Self::Plus3 => Lookup::Present(Token::OpPlus3),
            Self::Minus3 => Lookup::Present(Token::OpMinus3),
            Self::Concat => Lookup::Present(Token::OpConcat),
            Self::Range => Lookup::Present(Token::OpRange),
            Self::Step => Lookup::Present(Token::OpStep),
            Self::LeftArrow => Lookup::Present(Token::OpLeftArrow),
            Self::Arrow => Lookup::Present(Token::OpArrow),
            Self::FatArrow => Lookup::Present(Token::OpFatArrow),
            Self::Default => Lookup::Present(Token::OpDefault),
            Self::When => Lookup::Present(Token::OpWhen),
            Self::DoubleColon => Lookup::Present(Token::OpDoubleColon),
            Self::Bar => Lookup::Present(Token::OpBar),
            Self::Amp => Lookup::Present(Token::OpAmp),
            Self::At => Lookup::Present(Token::OpAt),
            Self::Caret => Lookup::Present(Token::OpCaret),
            Self::Dot => Lookup::Present(Token::OpDot),
            Self::ArrowL3 => Lookup::Present(Token::OpArrowL3),
            Self::ArrowR3 => Lookup::Present(Token::OpArrowR3),
            Self::ArrowLTilde => Lookup::Present(Token::OpArrowLTilde),
            Self::ArrowRTilde => Lookup::Present(Token::OpArrowRTilde),
            Self::LtTilde => Lookup::Present(Token::OpLtTilde),
            Self::TildeGt => Lookup::Present(Token::OpTildeGt),
            Self::LtTildeGt => Lookup::Present(Token::OpLtTildeGt),
            Self::Choice => Lookup::Present(Token::OpChoice),
        }
    }
}

/// Map a leaf [`NodeKind`] to its direct lexical [`Token`].
#[must_use = "returns the lexical token kind for a leaf AST node"]
#[inline]
pub const fn leaf_token_for_node(node: NodeKind) -> Lookup {
    match node {
        NodeKind::Identifier => Lookup::Present(Token::IdentifierLex),
        NodeKind::Alias => Lookup::Present(Token::AliasLex),
        NodeKind::Atom => Lookup::Present(Token::AtomLex),
        NodeKind::Keyword => Lookup::Present(Token::KeywordLex),
        NodeKind::Integer => Lookup::Present(Token::IntegerLex),
        NodeKind::Float => Lookup::Present(Token::FloatLex),
        NodeKind::Char => Lookup::Present(Token::CharLex),
        NodeKind::Boolean => Lookup::Present(Token::BooleanLex),
        NodeKind::Nil => Lookup::Present(Token::NilLex),
        NodeKind::OperatorIdentifier => Lookup::Present(Token::OperatorIdentifierLex),
        NodeKind::QuotedContent => Lookup::Present(Token::QuotedContentLex),
        NodeKind::EscapeSequence => Lookup::Present(Token::EscapeSequenceLex),
        NodeKind::SigilName => Lookup::Present(Token::SigilNameLex),
        NodeKind::SigilModifiers => Lookup::Present(Token::SigilModifiersLex),
        NodeKind::Source
        | NodeKind::AccessCall
        | NodeKind::AfterBlock
        | NodeKind::AnonymousFunction
        | NodeKind::Arguments
        | NodeKind::BinaryOperator
        | NodeKind::Bitstring
        | NodeKind::Block
        | NodeKind::Body
        | NodeKind::Call
        | NodeKind::CatchBlock
        | NodeKind::Charlist
        | NodeKind::DoBlock
        | NodeKind::Dot
        | NodeKind::ElseBlock
        | NodeKind::Interpolation
        | NodeKind::Keywords
        | NodeKind::List
        | NodeKind::Map
        | NodeKind::MapContent
        | NodeKind::Pair
        | NodeKind::QuotedAtom
        | NodeKind::QuotedKeyword
        | NodeKind::RescueBlock
        | NodeKind::Sigil
        | NodeKind::StabClause
        | NodeKind::String
        | NodeKind::Struct
        | NodeKind::Tuple
        | NodeKind::UnaryOperator => Lookup::Absent,
    }
}

/// Map a lexical token to its direct unnamed/punctuation [`Token`].
#[must_use = "returns the vocabulary token kind for an unnamed lexical token"]
#[inline]
pub fn lex_to_token(tok: LexToken, source: ParserSource<'_>) -> Lookup {
    let op = op_of_lex_kind(tok.kind);
    if op != Operator::None {
        return op.token_kind();
    }
    if matches!(tok.kind, LexKind::SigilOpen | LexKind::QuotedEnd) {
        return delim_token_for_slice(tok, ExSourceSlice(source.as_ref()));
    }
    non_op_lex_to_token(tok.kind)
}

/// Map a non-operator, non-quoted-delimiter [`LexKind`] to its direct [`Token`].
#[inline]
fn non_op_lex_to_token(kind: LexKind) -> Lookup {
    const MAP: [(LexKind, Token); 28] = [
        (LexKind::KwDo, Token::KwDo),
        (LexKind::KwEnd, Token::KwEnd),
        (LexKind::KwFn, Token::KwFn),
        (LexKind::KwAfter, Token::KwAfter),
        (LexKind::KwCatch, Token::KwCatch),
        (LexKind::KwElse, Token::KwElse),
        (LexKind::KwRescue, Token::KwRescue),
        (LexKind::KwTrue, Token::KwTrue),
        (LexKind::KwFalse, Token::KwFalse),
        (LexKind::KwNil, Token::KwNil),
        (LexKind::LParen, Token::LParen),
        (LexKind::RParen, Token::RParen),
        (LexKind::LBracket, Token::LBracket),
        (LexKind::RBracket, Token::RBracket),
        (LexKind::LBrace, Token::LBrace),
        (LexKind::RBrace, Token::RBrace),
        (LexKind::InterpEnd, Token::RBrace),
        (LexKind::LBitstring, Token::LBitstring),
        (LexKind::RBitstring, Token::RBitstring),
        (LexKind::Percent, Token::Percent),
        (LexKind::Comma, Token::Comma),
        (LexKind::Semicolon, Token::Semicolon),
        (LexKind::Colon, Token::Colon),
        (LexKind::QuotedAtomColon, Token::Colon),
        (LexKind::SigilTilde, Token::Tilde),
        (LexKind::InterpStart, Token::InterpStart),
        (LexKind::StringStart, Token::DoubleQuote),
        (LexKind::CharlistStart, Token::SingleQuote),
    ];
    for &(lex_k, tok_k) in &MAP {
        if lex_k == kind {
            return Lookup::Present(tok_k);
        }
    }
    Lookup::Absent
}

/// Map a sigil or quoted delimiter token (`SigilOpen` / `QuotedEnd`) to its [`Token`].
fn delim_token_for_slice(tok: LexToken, source: ExSourceSlice<'_>) -> Lookup {
    const DELIMS: [(&str, Token); 14] = [
        (ELIXIR_DELIM_DQUOTE, Token::DoubleQuote),
        (ELIXIR_DELIM_DHEREDOC, Token::DoubleQuote),
        (ELIXIR_DELIM_SQUOTE, Token::SingleQuote),
        (ELIXIR_DELIM_SHEREDOC, Token::SingleQuote),
        (ELIXIR_OP_SLASH, Token::OpSlash),
        (ELIXIR_OP_BAR, Token::OpBar),
        (ELIXIR_DELIM_LPAREN, Token::LParen),
        (ELIXIR_DELIM_RPAREN, Token::RParen),
        (ELIXIR_DELIM_LBRACKET, Token::LBracket),
        (ELIXIR_DELIM_RBRACKET, Token::RBracket),
        (ELIXIR_DELIM_LBRACE, Token::LBrace),
        (ELIXIR_DELIM_RBRACE, Token::RBrace),
        (ELIXIR_OP_LT, Token::OpLt),
        (ELIXIR_OP_GT, Token::OpGt),
    ];
    if tok.flags.has_any(LexFlags(TOK_FLAG_HEREDOC)) == LexFlag::Yes {
        if tok.flags.has_any(LexFlags(TOK_FLAG_SINGLE_QUOTE)) == LexFlag::Yes {
            return Lookup::Present(Token::SingleQuote);
        }
        return Lookup::Present(Token::DoubleQuote);
    }
    let (Ok(start), Ok(end)) = (
        tok.start.to_byte_offset().map(usize::from),
        tok.end.to_byte_offset().map(usize::from),
    ) else {
        return Lookup::Absent;
    };
    let Some(slice) = source.0.get(start..end) else {
        return Lookup::Absent;
    };
    for &(pat, tok_kind) in &DELIMS {
        if slice == pat {
            return Lookup::Present(tok_kind);
        }
    }
    Lookup::Absent
}

/// Map an [`LexKind`] operator token to its [`Operator`].
#[inline]
pub(crate) const fn op_of_lex_kind(kind: LexKind) -> Operator {
    match kind {
        LexKind::OpPipe => Operator::Pipe,
        LexKind::OpMatch => Operator::Match,
        LexKind::OpEq => Operator::Eq,
        LexKind::OpNeq => Operator::Neq,
        LexKind::OpStrictEq => Operator::StrictEq,
        LexKind::OpStrictNeq => Operator::StrictNeq,
        LexKind::OpRegexMatch => Operator::RegexMatch,
        LexKind::OpLt => Operator::Lt,
        LexKind::OpGt => Operator::Gt,
        LexKind::OpLe => Operator::Le,
        LexKind::OpGe => Operator::Ge,
        LexKind::OpAnd => Operator::And,
        LexKind::OpOr => Operator::Or,
        LexKind::OpBitAnd => Operator::BitAnd,
        LexKind::OpBitOr => Operator::BitOr,
        LexKind::OpBitXor => Operator::BitXor,
        LexKind::OpBitNot => Operator::BitNot,
        LexKind::OpKwAnd => Operator::KwAnd,
        LexKind::OpKwOr => Operator::KwOr,
        LexKind::OpKwNot => Operator::KwNot,
        LexKind::OpBang => Operator::Bang,
        LexKind::OpIn => Operator::In,
        LexKind::OpPlus => Operator::Plus,
        LexKind::OpMinus => Operator::Minus,
        LexKind::OpStar => Operator::Star,
        LexKind::OpSlash => Operator::Slash,
        LexKind::OpPower => Operator::Power,
        LexKind::OpPlusPlus => Operator::PlusPlus,
        LexKind::OpMinusMinus => Operator::MinusMinus,
        LexKind::OpPlus3 => Operator::Plus3,
        LexKind::OpMinus3 => Operator::Minus3,
        LexKind::OpConcat => Operator::Concat,
        LexKind::OpRange => Operator::Range,
        LexKind::OpStep => Operator::Step,
        LexKind::OpLeftArrow => Operator::LeftArrow,
        LexKind::OpArrow => Operator::Arrow,
        LexKind::OpFatArrow => Operator::FatArrow,
        LexKind::OpDefault => Operator::Default,
        LexKind::OpWhen => Operator::When,
        LexKind::OpDoubleColon => Operator::DoubleColon,
        LexKind::OpBar => Operator::Bar,
        LexKind::OpAmp => Operator::Amp,
        LexKind::OpAt => Operator::At,
        LexKind::OpCaret => Operator::Caret,
        LexKind::OpDot => Operator::Dot,
        LexKind::OpArrowL3 => Operator::ArrowL3,
        LexKind::OpArrowR3 => Operator::ArrowR3,
        LexKind::OpArrowLTilde => Operator::ArrowLTilde,
        LexKind::OpArrowRTilde => Operator::ArrowRTilde,
        LexKind::OpLtTilde => Operator::LtTilde,
        LexKind::OpTildeGt => Operator::TildeGt,
        LexKind::OpLtTildeGt => Operator::LtTildeGt,
        LexKind::OpChoice => Operator::Choice,
        LexKind::Eof
        | LexKind::Ident
        | LexKind::Alias
        | LexKind::Atom
        | LexKind::Keyword
        | LexKind::Integer
        | LexKind::Float
        | LexKind::Char
        | LexKind::Ellipsis
        | LexKind::KwDo
        | LexKind::KwEnd
        | LexKind::KwFn
        | LexKind::KwAfter
        | LexKind::KwCatch
        | LexKind::KwElse
        | LexKind::KwRescue
        | LexKind::KwTrue
        | LexKind::KwFalse
        | LexKind::KwNil
        | LexKind::LParen
        | LexKind::RParen
        | LexKind::LBracket
        | LexKind::RBracket
        | LexKind::LBrace
        | LexKind::RBrace
        | LexKind::LBitstring
        | LexKind::RBitstring
        | LexKind::Percent
        | LexKind::Comma
        | LexKind::Semicolon
        | LexKind::Colon
        | LexKind::StringStart
        | LexKind::CharlistStart
        | LexKind::QuotedAtomColon
        | LexKind::SigilTilde
        | LexKind::SigilName
        | LexKind::SigilOpen
        | LexKind::QuotedContent
        | LexKind::EscapeSequence
        | LexKind::InterpStart
        | LexKind::InterpEnd
        | LexKind::QuotedEnd
        | LexKind::SigilModifiers => Operator::None,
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
    pub(crate) op: Operator,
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
pub(crate) fn classify_infix(cur: LexToken, next: LexToken) -> ElixirInfixLookup {
    if cur.flags.has_any(LexFlags(TOK_FLAG_PRECEDED_BY_NEWLINE)) == LexFlag::Yes
        && matches!(cur.kind, LexKind::OpPlus | LexKind::OpMinus)
        && cur.flags.has_any(LexFlags(TOK_FLAG_FOLLOWED_BY_SPACE)) == LexFlag::No
    {
        return ElixirInfixLookup::None;
    }
    if cur.kind == LexKind::OpKwNot && next.kind == LexKind::OpIn {
        return ElixirInfixLookup::Op(ElixirInfixOp {
            left_bp: BindingPower(52_u8),
            right_bp: BindingPower(53_u8),
            op: Operator::NotIn,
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
const fn infix_binding_power(op: Operator) -> ElixirBpPair {
    match op {
        Operator::LeftArrow | Operator::Default => {
            ElixirBpPair::Pair(BindingPower(10_u8), BindingPower(11_u8))
        }
        Operator::When => ElixirBpPair::Pair(BindingPower(14_u8), BindingPower(13_u8)),
        Operator::DoubleColon => ElixirBpPair::Pair(BindingPower(18_u8), BindingPower(17_u8)),
        Operator::Bar => ElixirBpPair::Pair(BindingPower(22_u8), BindingPower(21_u8)),
        Operator::FatArrow => ElixirBpPair::Pair(BindingPower(24_u8), BindingPower(23_u8)),
        Operator::Match => ElixirBpPair::Pair(BindingPower(28_u8), BindingPower(27_u8)),
        Operator::Or | Operator::BitOr | Operator::KwOr => {
            ElixirBpPair::Pair(BindingPower(32_u8), BindingPower(33_u8))
        }
        Operator::And | Operator::BitAnd | Operator::KwAnd => {
            ElixirBpPair::Pair(BindingPower(36_u8), BindingPower(37_u8))
        }
        Operator::Eq
        | Operator::Neq
        | Operator::RegexMatch
        | Operator::StrictEq
        | Operator::StrictNeq => ElixirBpPair::Pair(BindingPower(40_u8), BindingPower(41_u8)),
        Operator::Lt | Operator::Gt | Operator::Le | Operator::Ge => {
            ElixirBpPair::Pair(BindingPower(44_u8), BindingPower(45_u8))
        }
        Operator::Pipe
        | Operator::ArrowL3
        | Operator::ArrowR3
        | Operator::ArrowLTilde
        | Operator::ArrowRTilde
        | Operator::LtTilde
        | Operator::TildeGt
        | Operator::LtTildeGt
        | Operator::Choice => ElixirBpPair::Pair(BindingPower(48_u8), BindingPower(49_u8)),
        Operator::In | Operator::NotIn => {
            ElixirBpPair::Pair(BindingPower(52_u8), BindingPower(53_u8))
        }
        Operator::BitXor => ElixirBpPair::Pair(BindingPower(56_u8), BindingPower(57_u8)),
        Operator::Step => ElixirBpPair::Pair(BindingPower(58_u8), BindingPower(57_u8)),
        Operator::Range
        | Operator::PlusPlus
        | Operator::MinusMinus
        | Operator::Plus3
        | Operator::Minus3
        | Operator::Concat => ElixirBpPair::Pair(BindingPower(60_u8), BindingPower(59_u8)),
        Operator::Plus | Operator::Minus => {
            ElixirBpPair::Pair(BindingPower(64_u8), BindingPower(65_u8))
        }
        Operator::Star | Operator::Slash => {
            ElixirBpPair::Pair(BindingPower(68_u8), BindingPower(69_u8))
        }
        Operator::Power => ElixirBpPair::Pair(BindingPower(76_u8), BindingPower(77_u8)),
        Operator::None
        | Operator::BitNot
        | Operator::KwNot
        | Operator::Bang
        | Operator::Arrow
        | Operator::Amp
        | Operator::At
        | Operator::Caret
        | Operator::Dot => ElixirBpPair::None,
    }
}

/// Whether `tok` can begin a parenless call argument after an identifier or remote dot call.
pub(crate) fn can_start_parenless_arg(tok: LexToken, next: LexToken) -> LexFlag {
    if tok.flags.has_any(LexFlags(TOK_FLAG_PRECEDED_BY_NEWLINE)) == LexFlag::Yes {
        return LexFlag::No;
    }
    if matches!(tok.kind, LexKind::OpPlus | LexKind::OpMinus) {
        if tok.flags.has_any(LexFlags(TOK_FLAG_PRECEDED_BY_SPACE)) == LexFlag::Yes
            && tok.flags.has_any(LexFlags(TOK_FLAG_FOLLOWED_BY_SPACE)) == LexFlag::No
        {
            return LexFlag::Yes;
        }
        return LexFlag::No;
    }
    if tok.kind == LexKind::OpKwNot && next.kind == LexKind::OpIn {
        return LexFlag::No;
    }
    if matches!(
        tok.kind,
        LexKind::Ident
            | LexKind::Alias
            | LexKind::Atom
            | LexKind::Keyword
            | LexKind::Integer
            | LexKind::Float
            | LexKind::Char
            | LexKind::Ellipsis
            | LexKind::KwFn
            | LexKind::KwTrue
            | LexKind::KwFalse
            | LexKind::KwNil
            | LexKind::OpBang
            | LexKind::OpKwNot
            | LexKind::OpCaret
            | LexKind::OpBitNot
            | LexKind::OpAt
            | LexKind::OpAmp
            | LexKind::LParen
            | LexKind::LBracket
            | LexKind::LBrace
            | LexKind::LBitstring
            | LexKind::Percent
            | LexKind::StringStart
            | LexKind::CharlistStart
            | LexKind::QuotedAtomColon
            | LexKind::SigilTilde
    ) {
        LexFlag::Yes
    } else {
        LexFlag::No
    }
}

/// Whether `kind` is an operator that can appear as an `operator_identifier` after `.` or `&`.
pub(crate) const fn is_operator_ident_kind(kind: LexKind) -> LexFlag {
    let op = op_of_lex_kind(kind);
    if matches!(op, Operator::None | Operator::Dot) {
        LexFlag::No
    } else {
        LexFlag::Yes
    }
}

const _: () = assert!(size_of::<Operator>() == 1_usize, "Operator must be 1 byte");
